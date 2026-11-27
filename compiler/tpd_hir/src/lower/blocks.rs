//! Block lowering for call argument shapes.

use std::collections::HashMap;

use tpd_config::RuleShape;
use tpd_span::Name;
use tpd_syntax::{AstNode, Block, Statement, SyntaxKind, Value};

use crate::context::{CallKind, Context, Scope};
use crate::hir::{HirArena, HirBlock};
use crate::id::HirId;
use crate::keywords::{is_effect_field, is_trigger_field, is_weight_container};
use crate::lower::scopes::{ScopeChain, ScopeStep};
use crate::lower::shapes::{BlockShapeInfo, collect_block_info};
use crate::lower::{LowerSite, Lowerer, lower_atom, span_of};

impl Lowerer<'_> {
    /// Lowers a block under a known effect/trigger call using per-key argument roles from
    /// the CWTools signature.
    ///
    /// Fields can carry `## push_scope`; the field's block then runs in that scope (an open
    /// `any` scope keeps the contents unchecked). `## replace_scope` bindings are recorded in
    /// the schema but not applied by lowering yet, because the config uses them for block
    /// kinds whose engine scope differs from the annotation's `this` value.
    pub(super) fn lower_block_shaped(
        &self,
        arena: &mut HirArena,
        block: &Block,
        info: &BlockShapeInfo,
        chain: &ScopeChain<'_>,
        site: &LowerSite<'_>,
        parent: Option<HirId>,
    ) -> HirId {
        let block_id = arena.push_block(
            HirBlock {
                context: info.default_context,
                scope: chain.current().clone(),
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
                        // Scope annotations only exist for a handful of fields; skip the
                        // lookup for the common case.
                        let field_scope = if info.scopes.is_empty() {
                            None
                        } else {
                            info.scopes.get(key.as_str())
                        };
                        // A collection wrapper block (`input = { input = game:all_states
                        // operators = ... }`) tells the element scope its `operators.limit`
                        // runs in.
                        let collection_element = if key.as_str().eq_ignore_ascii_case("input")
                            || key.as_str().eq_ignore_ascii_case("collection")
                        {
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
                            scope_shape: None,
                            collection_element,
                            in_definition: site.in_definition,
                            context_role: None,
                            parent_key: site.parent_key.clone(),
                            focus: site.focus,
                        };
                        items.push(self.lower_statement(
                            arena,
                            &child,
                            child_context,
                            chain,
                            &child_site,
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
                            chain,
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

    /// Context and scope a statement's block enters.
    pub(super) fn child_context(
        &self,
        key: &str,
        call: CallKind,
        context: Context,
        chain: &ScopeChain<'_>,
    ) -> (Context, Scope, ScopeStep) {
        let current = chain.current();
        if is_trigger_field(key) {
            return (Context::Trigger, current.clone(), ScopeStep::Keep);
        }
        if is_effect_field(key) {
            return (Context::Effect, current.clone(), ScopeStep::Keep);
        }
        match call {
            CallKind::Effect if context != Context::Data => match self.scope_after_effect(key) {
                Some(pushed) => (Context::Effect, pushed, ScopeStep::Push),
                None => (Context::Effect, current.clone(), ScopeStep::Keep),
            },
            CallKind::Trigger if context != Context::Data => match self.scope_after_trigger(key) {
                Some(pushed) => (Context::Trigger, pushed, ScopeStep::Push),
                None => (Context::Trigger, current.clone(), ScopeStep::Keep),
            },
            CallKind::ScriptedEffect if context != Context::Data => {
                (Context::Effect, current.clone(), ScopeStep::Keep)
            }
            CallKind::ScriptedTrigger if context != Context::Data => {
                (Context::Trigger, current.clone(), ScopeStep::Keep)
            }
            CallKind::Effect
            | CallKind::Trigger
            | CallKind::ScriptedEffect
            | CallKind::ScriptedTrigger
            | CallKind::Unknown => (context, current.clone(), ScopeStep::Keep),
        }
    }

    /// Per-key argument roles and scope annotations of one effect/trigger call.
    pub(super) fn block_shape_info(&self, name: &str, call: CallKind) -> BlockShapeInfo {
        let mut info = BlockShapeInfo {
            roles: HashMap::new(),
            scopes: HashMap::new(),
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

    /// Scope of the elements in an anonymous collection block.
    ///
    /// The engine runs `operators.limit` in the scope of the collection elements; the
    /// built-in `input = game:...` names are the only statically known source of that scope.
    pub(super) fn collection_element_scope(&self, block: &Block) -> Option<Scope> {
        for statement in block.statements() {
            let Some(key) = statement.key_token() else {
                continue;
            };
            if !key.text().eq_ignore_ascii_case("input") {
                continue;
            }
            let atom = statement.value()?.text().trim().to_ascii_lowercase();
            let scope = match atom.as_str() {
                "game:all_states" => "state",
                "game:all_countries"
                | "game:all_possible_countries"
                | "country:faction_members" => "country",
                _ => continue,
            };
            return Some(self.scope_from_annotation(scope));
        }
        None
    }

    pub(super) fn block_has_effect(&self, block: &Block) -> bool {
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
}
