//! Context-aware lowering of PDX script into the HIR.
//!
//! Lowering walks the syntax tree once and writes a flat [`HirArena`]: every statement,
//! anonymous block and bare atom becomes one node addressed by [`HirId`]. The traversal
//! computes the classification (context, scope, call kind, focus context), reads spans,
//! operators and quoted-atom flags off the syntax tree, and then the syntax tree can be
//! dropped; nothing in the HIR points back into it.

use std::collections::{HashMap, HashSet};

use tpd_config::{RuleShape, Schema};
use tpd_span::{Name, Span};
use tpd_syntax::{AstNode, Block, SourceFile, Statement, SyntaxKind, SyntaxNode, Value};

use crate::context::{CallKind, Context, Scope};
use crate::hir::{AtomValue, HirArena, HirBlock, HirFile, HirStatement, HirValue, Operator};
use crate::id::HirId;
use crate::keywords::{
    is_effect_field, is_scope_keyword, is_trigger_field, is_weight_container, literal_scope,
    scope_for_block_key,
};
use crate::lower::shapes::{BlockShapeInfo, collect_block_info, is_weight_entry};
use crate::text::clean_atom;

mod shapes;

/// Context-aware lowering.
pub struct Lowerer<'a> {
    schema: &'a Schema,
    scripted_effects: &'a HashSet<Name>,
    scripted_triggers: &'a HashSet<Name>,
    scope_blocks: Option<&'a HashMap<Name, Scope>>,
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
        }
    }

    /// Registers definition ids that introduce a scope (`character_id = { ... }`).
    #[must_use]
    pub fn with_scope_blocks(mut self, blocks: &'a HashMap<Name, Scope>) -> Self {
        self.scope_blocks = Some(blocks);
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
        let mut arena = HirArena::default();
        let site = LowerSite {
            data_starts,
            parent_key: None,
            focus: false,
        };
        let roots = source
            .elements()
            .filter_map(|element| {
                self.lower_element(
                    &mut arena,
                    &element,
                    root_context,
                    &Scope::Unknown,
                    &site,
                    None,
                )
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
        scope: &Scope,
        site: &LowerSite<'_>,
        parent: Option<HirId>,
    ) -> Option<HirId> {
        match element.kind() {
            SyntaxKind::Statement => {
                let statement = Statement::cast(element.clone())?;
                Some(self.lower_statement(arena, &statement, context, scope, site, parent))
            }
            SyntaxKind::Block => {
                let block = Block::cast(element.clone())?;
                Some(self.lower_block(arena, &block, context, scope, site, parent))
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
        scope: &Scope,
        site: &LowerSite<'_>,
        parent: Option<HirId>,
    ) -> HirId {
        let key = statement
            .key_token()
            .map_or_else(|| Name::new(""), |token| Name::new(token.text()));
        let span = span_of(statement.syntax());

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
        let (mut child_context, mut child_scope) = self.child_context(lookup, call, context, scope);

        let block = statement.block();
        if block.is_some()
            && let Some(scoped) = literal_scope(lookup)
        {
            // `state = { ... }` / `country = { ... }` are scope blocks even when a schema
            // function with the same key exists.
            call = CallKind::Unknown;
            child_context = context;
            child_scope = scoped;
        }
        if context == Context::Data
            && key == "option"
            && block
                .as_ref()
                .is_some_and(|block| !self.block_has_effect(block))
        {
            // Game-rule `option = { name/text/... }` is data, not an event option.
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
        } else if !call.is_call()
            && let Some(scoped) = scope_for_block_key(lookup)
            && !is_weight_entry(lookup, site.parent_key.as_deref())
        {
            child_scope = scoped;
        } else if is_scope_keyword(lookup) {
            let lowered = lookup.to_ascii_lowercase();
            child_scope = match lowered.as_str() {
                "root" | "this" | "prev" | "from" | "prevprev" | "prevprevprev"
                | "prevprevprevprev" => scope.clone(),
                other => literal_scope(other).unwrap_or(Scope::Unknown),
            };
        }

        // A statement is focus-scoped when it is a focus definition or sits inside one; the
        // flag replaces a syntax-ancestor scan for `inside_focus_definition` consumers.
        let focus_context = site.focus || matches!(key.as_str(), "focus" | "shared_focus");
        let shaped = block.as_ref().filter(|_| {
            context != Context::Data && matches!(call, CallKind::Effect | CallKind::Trigger)
        });
        let shape_info = shaped.map(|_| self.block_shape_info(lookup, call));
        let child_site = LowerSite {
            data_starts: site.data_starts,
            parent_key: Some(Name::new(lookup)),
            focus: focus_context,
        };

        let statement_id = arena.push_statement(
            HirStatement {
                key,
                schema_key,
                context,
                call,
                scope: scope.clone(),
                span,
                operator: operator_of(statement),
                focus_context,
                value: HirValue::None,
            },
            parent,
        );
        let value = if let Some(block) = &block {
            if let Some(info) = &shape_info {
                HirValue::Block(self.lower_block_shaped(
                    arena,
                    block,
                    info,
                    &child_scope,
                    &child_site,
                    Some(statement_id),
                ))
            } else {
                HirValue::Block(self.lower_block(
                    arena,
                    block,
                    child_context,
                    &child_scope,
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
        scope: &Scope,
        site: &LowerSite<'_>,
        parent: Option<HirId>,
    ) -> HirId {
        let block_id = arena.push_block(
            HirBlock {
                context,
                scope: scope.clone(),
                span: span_of(block.syntax()),
                items: Vec::new(),
            },
            parent,
        );
        let items = block
            .elements()
            .filter_map(|element| {
                self.lower_element(arena, &element, context, scope, site, Some(block_id))
            })
            .collect();
        arena.set_block_items(block_id, items);
        block_id
    }

    /// Lowers a block under a known effect/trigger call using per-key argument roles from
    /// the CWTools signature.
    fn lower_block_shaped(
        &self,
        arena: &mut HirArena,
        block: &Block,
        info: &BlockShapeInfo,
        scope: &Scope,
        site: &LowerSite<'_>,
        parent: Option<HirId>,
    ) -> HirId {
        let block_id = arena.push_block(
            HirBlock {
                context: info.default_context,
                scope: scope.clone(),
                span: span_of(block.syntax()),
                items: Vec::new(),
            },
            parent,
        );
        let mut items = Vec::new();
        for element in block.elements() {
            match element.kind() {
                SyntaxKind::Statement => {
                    if let Some(child) = Statement::cast(element.clone()) {
                        let key = child
                            .key_token()
                            .map_or_else(|| Name::new(""), |token| Name::new(token.text()));
                        let dynamic_weight =
                            site.parent_key.as_deref().is_some_and(is_weight_container)
                                && !key.chars().all(|character| character.is_ascii_digit());
                        let child_context = if dynamic_weight {
                            Context::Data
                        } else {
                            info.roles
                                .get(key.as_str())
                                .copied()
                                .unwrap_or(info.default_context)
                        };
                        items.push(self.lower_statement(
                            arena,
                            &child,
                            child_context,
                            scope,
                            site,
                            Some(block_id),
                        ));
                    }
                }
                SyntaxKind::Block => {
                    if let Some(nested) = Block::cast(element.clone()) {
                        items.push(self.lower_block(
                            arena,
                            &nested,
                            info.default_context,
                            scope,
                            site,
                            Some(block_id),
                        ));
                    }
                }
                SyntaxKind::Value => {
                    if let Some(value) = Value::cast(element.clone()) {
                        items.push(arena.push_atom(lower_atom(&value), Some(block_id)));
                    }
                }
                _ => {}
            }
        }
        arena.set_block_items(block_id, items);
        block_id
    }

    fn child_context(
        &self,
        key: &str,
        call: CallKind,
        context: Context,
        scope: &Scope,
    ) -> (Context, Scope) {
        if is_trigger_field(key) {
            return (Context::Trigger, scope.clone());
        }
        if is_effect_field(key) {
            return (Context::Effect, scope.clone());
        }
        match call {
            CallKind::Effect if context != Context::Data => {
                (Context::Effect, self.scope_after_effect(key, scope))
            }
            CallKind::Trigger if context != Context::Data => {
                (Context::Trigger, self.scope_after_trigger(key, scope))
            }
            CallKind::ScriptedEffect if context != Context::Data => {
                (Context::Effect, scope.clone())
            }
            CallKind::ScriptedTrigger if context != Context::Data => {
                (Context::Trigger, scope.clone())
            }
            CallKind::Effect
            | CallKind::Trigger
            | CallKind::ScriptedEffect
            | CallKind::ScriptedTrigger
            | CallKind::Unknown => (context, scope.clone()),
        }
    }

    fn block_shape_info(&self, name: &str, call: CallKind) -> BlockShapeInfo {
        let mut info = BlockShapeInfo {
            roles: HashMap::new(),
            default_context: match call {
                CallKind::Effect => Context::Effect,
                CallKind::Trigger => Context::Trigger,
                CallKind::ScriptedEffect | CallKind::ScriptedTrigger | CallKind::Unknown => {
                    Context::Data
                }
            },
        };
        let shapes: Vec<&RuleShape> = match call {
            CallKind::Effect => self
                .schema
                .effects
                .get(name)
                .into_iter()
                .flatten()
                .map(|overload| &overload.rhs)
                .collect(),
            CallKind::Trigger => self
                .schema
                .triggers
                .get(name)
                .into_iter()
                .flatten()
                .map(|overload| &overload.rhs)
                .collect(),
            CallKind::ScriptedEffect | CallKind::ScriptedTrigger | CallKind::Unknown => Vec::new(),
        };
        for shape in shapes {
            collect_block_info(shape, &mut info);
        }
        info
    }

    fn block_has_effect(&self, block: &Block) -> bool {
        block.statements().any(|statement| {
            let Some(key) = statement.key_token() else {
                return false;
            };
            is_effect_field(key.text())
                || matches!(
                    self.resolve_name(key.text(), Context::Effect),
                    Some((CallKind::Effect | CallKind::ScriptedEffect, _))
                )
        })
    }

    fn scope_after_effect(&self, name: &str, scope: &Scope) -> Scope {
        if let Some(overloads) = self.schema.effects.get(name)
            && let Some(pushed) = overloads
                .iter()
                .find_map(|overload| overload.scope_out.clone())
        {
            return Scope::Known(pushed);
        }
        scope.clone()
    }

    /// Scope pushed by a scope-introducing trigger block (`any_owned_state`, ...).
    ///
    /// CWTools annotates iterator triggers with `## push_scope`; the block body then runs in
    /// that scope. Only one concrete annotation shared by every overload is trusted: `any`,
    /// several different scopes, or an overload without an annotation keep the enclosing
    /// scope (or leave it unknown), so nested scope checks stay conservative.
    fn scope_after_trigger(&self, name: &str, scope: &Scope) -> Scope {
        let Some(overloads) = self.schema.triggers.get(name) else {
            return scope.clone();
        };
        let mut pushed: Option<&Name> = None;
        for overload in overloads {
            let Some(candidate) = &overload.scope_out else {
                return scope.clone();
            };
            if !is_concrete_scope(candidate.as_str()) {
                return Scope::Unknown;
            }
            match pushed {
                Some(previous) if previous != candidate => return Scope::Unknown,
                Some(_) => {}
                None => pushed = Some(candidate),
            }
        }
        pushed.map_or_else(|| scope.clone(), |pushed| Scope::Known(pushed.clone()))
    }
}

/// True for a single concrete scope name, false for `any` and brace lists.
fn is_concrete_scope(scope: &str) -> bool {
    !scope.eq_ignore_ascii_case("any") && scope.split_whitespace().count() == 1
}

/// Per-block lowering inputs shared by the recursive calls.
struct LowerSite<'a> {
    data_starts: &'a HashSet<u32>,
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
