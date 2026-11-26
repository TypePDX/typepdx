//! DLC gating: reporting calls that require a DLC without a nearby guard.
//!
//! The guard scan is ancestor-dependent: a call is guarded when one of its six nearest
//! enclosing statements carries a matching `has_dlc`/`has_any_dlc` condition at nesting
//! depth three. Parent links in the arena provide that chain without syntax re-casts.

use tpd_hir::{CallKind, HirArena, HirFile, HirId, HirStatement};
use tpd_span::{FileSpan, Name, Span};

use super::Walker;

impl Walker<'_> {
    /// Reports calls whose accepted overloads all require a DLC without a nearby guard.
    pub(super) fn check_dlc_gate(&mut self, id: HirId, statement: &HirStatement, span: Span) {
        let lookup = statement
            .schema_key
            .as_deref()
            .unwrap_or(statement.key.as_str());
        let overloads: Vec<Option<Name>> = match statement.call {
            CallKind::Effect => self
                .schema
                .effect(lookup)
                .map(|overloads| {
                    overloads
                        .iter()
                        .map(|overload| overload.requires_dlc.clone())
                        .collect()
                })
                .unwrap_or_default(),
            CallKind::Trigger => self
                .schema
                .trigger(lookup)
                .map(|overloads| {
                    overloads
                        .iter()
                        .map(|overload| overload.requires_dlc.clone())
                        .collect()
                })
                .unwrap_or_default(),
            _ => return,
        };
        if overloads.is_empty() {
            return;
        }
        let mut required: Option<Name> = None;
        for candidate in &overloads {
            let Some(dlc) = candidate else {
                return;
            };
            match &required {
                None => required = Some(dlc.clone()),
                Some(existing) if existing != dlc => return,
                _ => {}
            }
        }
        let Some(dlc) = required else {
            return;
        };
        if has_dlc_guard(self.hir, id, &dlc) {
            return;
        }
        self.collector
            .push_dlc(&Name::new(lookup), &dlc, FileSpan::new(self.file, span));
    }
}

/// True when one of the six nearest enclosing statements has a matching DLC condition.
fn has_dlc_guard(hir: &HirFile, statement: HirId, dlc: &Name) -> bool {
    let arena = hir.arena();
    let mut current = Some(statement);
    let mut checked = 0_usize;
    while let Some(id) = current {
        if let Some(statement) = arena.statement(id) {
            checked = checked.saturating_add(1);
            if checked > 6 {
                break;
            }
            if let Some(block) = statement.block_id()
                && block_has_dlc(arena, block, dlc, 0)
            {
                return true;
            }
        }
        current = arena.parent(id);
    }
    false
}

fn block_has_dlc(arena: &HirArena, block: HirId, dlc: &Name, depth: usize) -> bool {
    if depth > 3 {
        return false;
    }
    for (_, child) in arena.statements(block) {
        if child.key == "has_dlc"
            && let Some(atom) = child.value.atom()
            && atom.as_str().eq_ignore_ascii_case(dlc.as_str())
        {
            return true;
        }
        if child.key == "has_any_dlc"
            && let Some(list) = child.block_id()
            && arena
                .atoms(list)
                .any(|atom| atom.as_str().eq_ignore_ascii_case(dlc.as_str()))
        {
            return true;
        }
        if let Some(nested) = child.block_id()
            && block_has_dlc(arena, nested, dlc, depth.saturating_add(1))
        {
            return true;
        }
    }
    false
}
