//! Context-aware lowering of PDX script into the HIR.
//!
//! Lowering walks the syntax tree once and writes a flat [`HirArena`]: every statement,
//! anonymous block and bare atom becomes one node addressed by [`HirId`]. The traversal
//! computes the classification (context, scope, call kind, focus context), reads spans,
//! operators and quoted-atom flags off the syntax tree, and then the syntax tree can be
//! dropped; nothing in the HIR points back into it.

use std::collections::{HashMap, HashSet};

use tpd_config::{FieldScope, Schema};
use tpd_span::{Name, Span};
use tpd_syntax::{AstNode, Block, SourceFile, Statement, SyntaxKind, SyntaxNode, Value};

use crate::context::{CallKind, Context, Scope};
use crate::hir::{AtomValue, HirArena, HirBlock, HirFile, HirStatement, HirValue, Operator};
use crate::id::HirId;
use crate::keywords::{
    is_localisation_command_block, is_scope_keyword, literal_scope, scope_for_block_key,
};
use crate::lower::scopes::{ScopeChain, ScopeStep};
use crate::lower::shapes::is_weight_entry;
use crate::text::clean_atom;

mod blocks;
mod scopes;
mod shapes;

pub use shapes::ScopeShape;

/// Context-aware lowering.
pub struct Lowerer<'a> {
    schema: &'a Schema,
    scripted_effects: &'a HashSet<Name>,
    scripted_triggers: &'a HashSet<Name>,
    scope_blocks: Option<&'a HashMap<Name, Scope>>,
    root_scope: Scope,
}

impl<'a> Lowerer<'a> {
    /// Creates a lowerer for a schema and the project's scripted function names.
    #[must_use]
    pub fn new(
        schema: &'a Schema,
        scripted_effects: &'a HashSet<Name>,
        scripted_triggers: &'a HashSet<Name>,
    ) -> Self {
        Self {
            schema,
            scripted_effects,
            scripted_triggers,
            scope_blocks: None,
            root_scope: Scope::Unknown,
        }
    }

    /// Registers definition ids that introduce a scope (`character_id = { ... }`).
    #[must_use]
    pub fn with_scope_blocks(mut self, blocks: &'a HashMap<Name, Scope>) -> Self {
        self.scope_blocks = Some(blocks);
        self
    }

    /// Sets the scope a whole lowered file starts in, which is what `ROOT` resolves to.
    ///
    /// The default is [`Scope::Unknown`]: a file does not record the scope it is executed
    /// in, so `ROOT` then stays unknown and the scope check reports nothing inside `ROOT`
    /// blocks instead of checking them against the current scope.
    #[must_use]
    pub fn with_root_scope(mut self, scope: Scope) -> Self {
        self.root_scope = scope;
        self
    }

    /// Lowers a parsed source file.
    ///
    /// `data_starts` contains the byte starts of known definition nodes. A statement at one
    /// of those offsets is a definition container even when its key collides with a built-in
    /// function name (`country_event`, `state`, `focus`, ...).
    #[must_use]
    pub fn lower_source(
        &self,
        source: &SourceFile,
        root_context: Context,
        data_starts: &HashSet<u32>,
    ) -> HirFile {
        self.lower_source_with_scope_shapes(source, root_context, data_starts, &HashMap::new())
    }

    /// Lowers a parsed source file with the scope annotations of its definition types.
    ///
    /// `definition_shapes` maps a definition's byte start to the scope annotations its type
    /// and subtype rules declare, so a definition body checks in the scope CWTools assigns
    /// to its fields (`available`/`visible`/...).
    #[must_use]
    pub fn lower_source_with_scope_shapes(
        &self,
        source: &SourceFile,
        root_context: Context,
        data_starts: &HashSet<u32>,
        definition_shapes: &HashMap<u32, ScopeShape>,
    ) -> HirFile {
        let mut arena = HirArena::default();
        let chain = ScopeChain::root(self.root_scope.clone());
        let site = LowerSite {
            data_starts,
            definition_shapes,
            field_scope: None,
            scope_shape: None,
            collection_element: None,
            in_definition: false,
            context_role: None,
            parent_key: None,
            focus: false,
        };
        let roots = source
            .elements()
            .filter_map(|element| {
                self.lower_element(&mut arena, &element, root_context, &chain, &site, None)
            })
            .collect();
        HirFile::new(arena, roots, root_context)
    }

    /// Classifies a key in a context.
    #[must_use]
    pub fn classify(&self, name: &str, context: Context) -> CallKind {
        self.resolve_name(name, context)
            .map_or(CallKind::Unknown, |(kind, _)| kind)
    }

    /// Resolves a key to its call kind and canonical schema key.
    ///
    /// Schema names are matched exactly, then lowercased and uppercased, which mirrors
    /// how PDX script freely mixes `if`/`IF`. Scripted functions are matched exactly.
    #[must_use]
    pub fn resolve_name(&self, name: &str, context: Context) -> Option<(CallKind, Name)> {
        if let Some(kind) = self.lookup(name, context) {
            return Some((kind, Name::new(name)));
        }
        if name.bytes().any(|byte| byte.is_ascii_uppercase()) {
            let lowered = name.to_ascii_lowercase();
            if let Some(kind) = self.lookup(&lowered, context) {
                return Some((kind, Name::new(lowered)));
            }
        }
        if name.bytes().any(|byte| byte.is_ascii_lowercase()) {
            let uppered = name.to_ascii_uppercase();
            if let Some(kind) = self.lookup(&uppered, context) {
                return Some((kind, Name::new(uppered)));
            }
        }
        if self.scripted_effects.contains(name) {
            return Some((CallKind::ScriptedEffect, Name::new(name)));
        }
        if self.scripted_triggers.contains(name) {
            return Some((CallKind::ScriptedTrigger, Name::new(name)));
        }
        None
    }

    fn lookup(&self, candidate: &str, context: Context) -> Option<CallKind> {
        let is_effect = self.schema.effects.contains_key(candidate);
        let is_trigger = self.schema.triggers.contains_key(candidate);
        match context {
            Context::Trigger => {
                if is_trigger {
                    Some(CallKind::Trigger)
                } else if is_effect {
                    Some(CallKind::Effect)
                } else {
                    None
                }
            }
            Context::Effect | Context::Data => {
                if is_effect {
                    Some(CallKind::Effect)
                } else if is_trigger {
                    Some(CallKind::Trigger)
                } else {
                    None
                }
            }
        }
    }

    fn lower_element(
        &self,
        arena: &mut HirArena,
        element: &SyntaxNode,
        context: Context,
        chain: &ScopeChain<'_>,
        site: &LowerSite<'_>,
        parent: Option<HirId>,
    ) -> Option<HirId> {
        match element.kind() {
            SyntaxKind::Statement => {
                let statement = Statement::cast(element.clone())?;
                Some(self.lower_statement(arena, &statement, context, chain, site, parent))
            }
            SyntaxKind::Block => {
                let block = Block::cast(element.clone())?;
                Some(self.lower_block(arena, &block, context, chain, site, parent))
            }
            SyntaxKind::Value => {
                let value = Value::cast(element.clone())?;
                Some(arena.push_atom(lower_atom(&value), parent))
            }
            _ => None,
        }
    }

    fn lower_statement(
        &self,
        arena: &mut HirArena,
        statement: &Statement,
        context: Context,
        chain: &ScopeChain<'_>,
        site: &LowerSite<'_>,
        parent: Option<HirId>,
    ) -> HirId {
        let key = statement
            .key_token()
            .map_or_else(|| Name::new(""), |token| Name::new(token.text()));
        let span = span_of(statement.syntax());
        let field_scope = site.field_scope;

        let resolved = self.resolve_name(key.as_str(), context);
        let (mut call, schema_key) = match resolved {
            Some((kind, canonical)) => (kind, Some(canonical)),
            None => (CallKind::Unknown, None),
        };
        if context == Context::Data
            && site.data_starts.contains(&span.start())
            && matches!(call, CallKind::Effect | CallKind::Trigger)
        {
            // Definition container whose key collides with a function name.
            call = CallKind::Unknown;
        }
        let lookup = schema_key.as_deref().unwrap_or(key.as_str());
        let (mut child_context, mut child_scope, mut child_step) =
            self.child_context(lookup, call, context, chain);

        let block = statement.block();
        if block.is_some()
            && let Some(scoped) = literal_scope(lookup)
        {
            // `state = { ... }` / `country = { ... }` are scope blocks even when a schema
            // function with the same key exists.
            call = CallKind::Unknown;
            child_context = context;
            child_scope = scoped;
            child_step = ScopeStep::Push;
        }
        // A definition field's script runs in the context its type rule declares while the
        // statement itself stays a data field (`immediate = { ... }` inside an event). This
        // runs before the game-rule `option` special case so an option body without effects
        // keeps the data context that makes its `name` a localisation reference.
        if context == Context::Data
            && key == "option"
            && block
                .as_ref()
                .is_some_and(|block| !self.block_has_effect(block))
        {
            // Game-rule `option = { name/text/... }` is data, not an event option.
            child_context = Context::Data;
        }
        // Localisation-command payloads are data, not script calls.
        // A definition field runs its block in the context its type rule declares.
        if block.is_some()
            && let Some(role) = site.context_role
        {
            child_context = role;
        }

        if block.is_some() && is_localisation_command_block(lookup) {
            child_context = Context::Data;
        }

        if !call.is_call()
            && context != Context::Data
            && let Some(scoped) = self
                .scope_blocks
                .and_then(|blocks| blocks.get(lookup))
                .cloned()
        {
            child_scope = scoped;
            child_step = ScopeStep::Push;
        } else if !call.is_call()
            && let Some(scoped) = scope_for_block_key(lookup)
            && !is_weight_entry(lookup, site.parent_key.as_deref())
        {
            child_scope = scoped;
            child_step = ScopeStep::Push;
        } else if is_scope_keyword(lookup) {
            let (scoped, step) = self.keyword_step(chain, &lookup.to_ascii_lowercase());
            child_scope = scoped;
            child_step = step;
        } else if let Some(scoped) = self.prefix_scope(lookup) {
            // `mio:<id> = { ... }` / `sp:<id> = { ... }`: the config link declares the
            // scope the prefix opens.
            child_scope = scoped;
            child_step = ScopeStep::Push;
        }
        // An anonymous collection's `operators.limit` block runs in the scope of the
        // collection elements (`input = game:all_states` -> state).
        if block.is_some()
            && lookup.eq_ignore_ascii_case("operators")
            && let Some(scoped) = &site.collection_element
        {
            child_scope = scoped.clone();
            child_step = ScopeStep::Push;
        }
        // CWTools field annotations change the scope the field's block enters: `push_scope`
        // enters the declared scope and `replace_scope.this` replaces the current scope
        // (the remaining `replace_scope` keys rebind keywords through the chain overrides).
        let overrides = self.chain_overrides(field_scope);
        if block.is_some() {
            if let Some(push) = field_scope.and_then(|field_scope| field_scope.push.as_ref()) {
                child_scope = self.scope_from_annotation(push.as_str());
                child_step = ScopeStep::Push;
            }
            if let Some(this) = &overrides.this {
                child_scope = this.clone();
                child_step = ScopeStep::Push;
            }
        }
        // A statement is focus-scoped when it is a focus definition or sits inside one; the
        // flag replaces a syntax-ancestor scan for `inside_focus_definition` consumers.
        let focus_context = site.focus || matches!(key.as_str(), "focus" | "shared_focus");
        let shape_info = block
            .as_ref()
            .filter(|_| {
                context != Context::Data && matches!(call, CallKind::Effect | CallKind::Trigger)
            })
            .map(|_| self.block_shape_info(lookup, call));
        // Definition containers carry the scope annotations of their content type.
        let definition_shape = block
            .as_ref()
            .and_then(|_| site.definition_shapes.get(&span.start()));
        let child_site = LowerSite {
            data_starts: site.data_starts,
            definition_shapes: site.definition_shapes,
            field_scope: None,
            scope_shape: site.scope_shape.or(definition_shape),
            collection_element: site.collection_element.clone(),
            in_definition: site.in_definition || definition_shape.is_some(),
            context_role: None,
            parent_key: Some(Name::new(lookup)),
            focus: focus_context,
        };

        let statement_id = arena.push_statement(
            HirStatement {
                key,
                schema_key,
                context,
                call,
                scope: chain.current().clone(),
                span,
                operator: operator_of(statement),
                focus_context,
                definition_field: site.in_definition,
                value: HirValue::None,
            },
            parent,
        );
        let value = if let Some(block) = &block {
            let child_chain = chain.entered(child_step, &child_scope, &overrides);
            if let Some(info) = &shape_info {
                HirValue::Block(self.lower_block_shaped(
                    arena,
                    block,
                    info,
                    &child_chain,
                    &child_site,
                    Some(statement_id),
                ))
            } else {
                HirValue::Block(self.lower_block(
                    arena,
                    block,
                    child_context,
                    &child_chain,
                    &child_site,
                    Some(statement_id),
                ))
            }
        } else if let Some(value) = statement.value() {
            HirValue::Atom(lower_atom(&value))
        } else {
            HirValue::None
        };
        arena.set_statement_value(statement_id, value);
        statement_id
    }

    fn lower_block(
        &self,
        arena: &mut HirArena,
        block: &Block,
        context: Context,
        chain: &ScopeChain<'_>,
        site: &LowerSite<'_>,
        parent: Option<HirId>,
    ) -> HirId {
        let block_id = arena.push_block(
            HirBlock {
                context,
                scope: chain.current().clone(),
                span: span_of(block.syntax()),
                items: Vec::new(),
            },
            parent,
        );
        let mut items = Vec::new();
        for element in block.elements() {
            if element.kind() == SyntaxKind::Statement {
                let Some(child) = Statement::cast(element.clone()) else {
                    continue;
                };
                let key = child
                    .key_token()
                    .map_or_else(String::new, |token| token.text().to_ascii_lowercase());
                let field_scope = site.scope_shape.and_then(|shape| shape.field(&key));
                let scope_shape = site.scope_shape.and_then(|shape| shape.child(&key));
                // Collection wrappers can also appear under data blocks (a definition's
                // `abort`/`enable` block), where the call-shape path never runs.
                let collection_element = if key == "input" || key == "collection" {
                    child
                        .block()
                        .and_then(|block| self.collection_element_scope(&block))
                } else {
                    site.collection_element.clone()
                };
                let child_site = LowerSite {
                    data_starts: site.data_starts,
                    definition_shapes: site.definition_shapes,
                    field_scope,
                    scope_shape,
                    collection_element,
                    in_definition: site.in_definition,
                    context_role: site.scope_shape.and_then(|shape| shape.context(&key)),
                    parent_key: site.parent_key.clone(),
                    focus: site.focus,
                };
                items.push(self.lower_statement(
                    arena,
                    &child,
                    context,
                    chain,
                    &child_site,
                    Some(block_id),
                ));
            } else if let Some(item) =
                self.lower_element(arena, &element, context, chain, site, Some(block_id))
            {
                items.push(item);
            }
        }
        arena.set_block_items(block_id, items);
        block_id
    }
}

/// Per-block lowering inputs shared by the recursive calls.
struct LowerSite<'a> {
    data_starts: &'a HashSet<u32>,
    /// Scope annotations of content definitions, keyed by definition byte start.
    definition_shapes: &'a HashMap<u32, ScopeShape>,
    /// Scope behaviour of the statement being lowered, when its rule field declares one.
    field_scope: Option<&'a FieldScope>,
    /// Scope annotations of the statement's block children.
    scope_shape: Option<&'a ScopeShape>,
    /// Element scope of the anonymous collection block being lowered, when known.
    collection_element: Option<Scope>,
    /// True when the statement sits inside a content definition body.
    in_definition: bool,
    /// Context the statement block runs in as declared by the enclosing type rule.
    context_role: Option<Context>,
    /// Lookup key of the statement that owns the block being lowered.
    parent_key: Option<Name>,
    /// True when the block sits inside a `focus`/`shared_focus` definition.
    focus: bool,
}

fn span_of(node: &SyntaxNode) -> Span {
    let range = node.text_range();
    Span::new(
        u32::from(range.start()) as usize,
        u32::from(range.end()) as usize,
    )
}

fn lower_atom(value: &Value) -> AtomValue {
    let raw = value.text();
    let quoted = raw.trim_start().starts_with('"');
    AtomValue::new(clean_atom(&raw), quoted, span_of(value.syntax()))
}

fn operator_of(statement: &Statement) -> Option<Operator> {
    let token = statement.operator_token()?;
    let operator = match token.kind() {
        SyntaxKind::Eq => Operator::Assign,
        SyntaxKind::Eq2 => Operator::Equals,
        SyntaxKind::Neq => Operator::NotEquals,
        SyntaxKind::Lt => Operator::Less,
        SyntaxKind::Gt => Operator::Greater,
        SyntaxKind::Le => Operator::LessOrEqual,
        SyntaxKind::Ge => Operator::GreaterOrEqual,
        SyntaxKind::Qeq => Operator::QueryAssign,
        _ => return None,
    };
    Some(operator)
}
