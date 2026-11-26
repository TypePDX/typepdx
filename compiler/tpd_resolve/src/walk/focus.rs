//! Focus tree selection and focus node collection.

use tpd_hir::{HirArena, HirId, HirNode, HirStatement, HirValue};
use tpd_project::{Clause, Condition};
use tpd_span::{FileSpan, Name};

use crate::types::{DefinitionCondition, FocusNode};

use super::Walker;

impl Walker<'_> {
    pub(super) fn walk_focus_tree(&mut self, block: HirId, guard: &Clause) {
        let arena = self.hir.arena();
        let tree_id = field_atom(arena, block, "id");
        for &item in arena.items(block) {
            match arena.node(item) {
                Some(HirNode::Statement(statement)) if statement.key == "focus" => {
                    self.walk_focus(statement, tree_id.as_ref(), guard);
                }
                Some(HirNode::Statement(statement)) => {
                    self.walk_statement(item, statement, None, false, guard);
                }
                Some(HirNode::Block(_)) => self.walk_block(item, None, false, guard),
                Some(HirNode::Atom(_)) | None => {}
            }
        }
    }

    fn walk_focus(&mut self, statement: &HirStatement, tree_id: Option<&Name>, guard: &Clause) {
        let span = statement.span;
        self.check_definition_cardinality(statement, span);
        let Some(name) = statement_id(self.hir.arena(), statement) else {
            return;
        };
        let mut prerequisites = Vec::new();
        if let Some(block) = statement.block_id() {
            let arena = self.hir.arena();
            for (_, child) in arena.statements(block) {
                if child.key != "prerequisite" {
                    continue;
                }
                let Some(prerequisites_block) = child.block_id() else {
                    continue;
                };
                for (_, prerequisite) in arena.statements(prerequisites_block) {
                    if prerequisite.key != "focus" && prerequisite.key != "shared_focus" {
                        continue;
                    }
                    if let HirValue::Atom(target) = &prerequisite.value {
                        prerequisites.push(target.name().clone());
                    }
                }
            }
        }
        self.collector.resolved.focus_nodes.push(FocusNode {
            tree_id: tree_id.cloned(),
            id: name.clone(),
            prerequisites,
            site: FileSpan::new(self.file, span),
        });
        let condition = tree_id
            .and_then(|id| self.collector.tree_conditions.get(id).cloned())
            .unwrap_or_else(Condition::unconditional);
        self.collector
            .resolved
            .definition_conditions
            .push(DefinitionCondition {
                type_name: Name::new("focus"),
                name,
                condition: condition.clone(),
            });
        let body_guard = if condition.alternatives.len() == 1 {
            guard.merged(&condition.alternatives[0])
        } else {
            guard.clone()
        };
        if let Some(block) = statement.block_id() {
            self.walk_block(block, None, false, &body_guard);
        }
    }

    pub(super) fn collect_tree_selection(&mut self, statement: &HirStatement) {
        let lookup = statement
            .schema_key
            .as_deref()
            .unwrap_or(statement.key.as_str());
        if lookup != "load_focus_tree" {
            return;
        }
        let Some(tree) = tree_from_load_call(self.hir.arena(), statement) else {
            return;
        };
        let entry = self
            .collector
            .tree_conditions
            .entry(tree)
            .or_insert_with(|| Condition {
                alternatives: Vec::new(),
            });
        if !entry.alternatives.contains(&self.guard) {
            entry.alternatives.push(self.guard.clone());
        }
    }
}

fn field_atom(arena: &HirArena, block: HirId, key: &str) -> Option<Name> {
    arena
        .field_atom(block, key)
        .map(|atom| atom.name().clone())
        .filter(|name| !name.is_empty())
}

fn statement_id(arena: &HirArena, statement: &HirStatement) -> Option<Name> {
    field_atom(arena, statement.block_id()?, "id")
}

fn tree_from_load_call(arena: &HirArena, statement: &HirStatement) -> Option<Name> {
    if let Some(block) = statement.block_id() {
        field_atom(arena, block, "tree")
    } else {
        statement
            .value
            .atom()
            .map(|atom| atom.name().clone())
            .filter(|name| !name.is_empty())
    }
}
