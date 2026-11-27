//! HIR walker that collects resolution facts.
//!
//! The walker is run twice over the project. The tree-selection pass only records the
//! guards under which focus trees are loaded; the content pass then collects unknown calls,
//! scope violations, references, shape violations, focus graphs and flag usage.
//!
//! This module owns the pass loop, the accumulators and the guard flow; the individual fact
//! collectors live in submodules by concern. Nodes are addressed by [`HirId`]; the walker
//! never re-derives syntax nodes or spans from the tree.

use std::collections::{HashMap, HashSet};

use tpd_config::Schema;
use tpd_hir::{CallKind, Context as HirContext, HirFile, HirId, HirNode, HirStatement};
use tpd_index::ContentDb;
use tpd_project::{Clause, Condition};
use tpd_span::{FileId, FileSpan, Name, Span};

use crate::guard::{self, TreeConditions};
use crate::types::{
    CardinalityViolation, DlcUse, RefKind, Reference, ResolvedProject, ScopeViolation, UnknownCall,
    ValueIssue, ValueIssueKind,
};

mod calls;
mod definitions;
mod dlc;
mod flags;
mod focus;
mod references;
mod rules;
mod scope;
mod shapes;
mod values;

/// Which facts the current pass collects.
#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum Pass {
    /// Collect `load_focus_tree` guard conditions only.
    Trees,
    /// Collect references, calls, focus graphs and definition availability.
    Content,
}

/// Accumulators shared across the whole project.
#[derive(Default)]
pub(crate) struct Collector {
    pub(crate) resolved: ResolvedProject,
    pub(crate) ref_index: HashMap<(RefKind, Name, Option<Clause>), usize>,
    pub(crate) unknown_index: HashMap<(Name, HirContext), usize>,
    pub(crate) violation_index: HashMap<(Name, Name), usize>,
    pub(crate) cardinality_index: HashMap<(Name, Name, u32, Option<u32>), usize>,
    pub(crate) value_issue_index: HashMap<(u8, Name, Name, String, String), usize>,
    pub(crate) dlc_seen: HashSet<(Name, Name)>,
    pub(crate) definition_types: HashMap<(FileId, u32), (Name, Name)>,
    pub(crate) tree_conditions: HashMap<Name, Condition>,
}

impl Collector {
    fn push_ref(&mut self, kind: RefKind, target: Name, condition: &Clause, site: FileSpan) {
        // Only variant-guard-sensitive kinds (focus references) keep occurrences separate
        // per guard; other kinds aggregate by target so a guard difference does not split one
        // undefined reference into several report rows.
        let guard_key = kind.guard_sensitive().then(|| condition.clone());
        let key = (kind.clone(), target.clone(), guard_key.clone());
        if let Some(index) = self.ref_index.get(&key) {
            if let Some(reference) = self.resolved.references.get_mut(*index) {
                reference.count = reference.count.saturating_add(1);
            }
            return;
        }
        let index = self.resolved.references.len();
        self.ref_index.insert(key, index);
        self.resolved.references.push(Reference {
            kind,
            target,
            condition: if guard_key.is_some() {
                condition.clone()
            } else {
                Clause::default()
            },
            site,
            count: 1,
        });
    }

    fn push_unknown(&mut self, name: &Name, context: HirContext, site: FileSpan) {
        let key = (name.clone(), context);
        if let Some(index) = self.unknown_index.get(&key) {
            if let Some(call) = self.resolved.unknown_calls.get_mut(*index) {
                call.count = call.count.saturating_add(1);
            }
            return;
        }
        let index = self.resolved.unknown_calls.len();
        self.unknown_index.insert(key, index);
        self.resolved.unknown_calls.push(UnknownCall {
            name: name.clone(),
            context,
            site,
            count: 1,
        });
    }

    fn push_violation(
        &mut self,
        name: &Name,
        scope: &Name,
        kind: CallKind,
        accepted_scopes: Vec<Name>,
        site: FileSpan,
    ) {
        let key = (name.clone(), scope.clone());
        if let Some(index) = self.violation_index.get(&key) {
            if let Some(violation) = self.resolved.scope_violations.get_mut(*index) {
                violation.count = violation.count.saturating_add(1);
            }
            return;
        }
        let index = self.resolved.scope_violations.len();
        self.violation_index.insert(key, index);
        self.resolved.scope_violations.push(ScopeViolation {
            name: name.clone(),
            kind,
            scope: scope.clone(),
            accepted_scopes,
            site,
            count: 1,
        });
    }

    fn push_cardinality(
        &mut self,
        name: &Name,
        field: &Name,
        min: u32,
        max: Option<u32>,
        actual: usize,
        site: FileSpan,
    ) {
        let key = (name.clone(), field.clone(), min, max);
        if let Some(index) = self.cardinality_index.get(&key) {
            if let Some(violation) = self.resolved.cardinality_violations.get_mut(*index) {
                violation.count = violation.count.saturating_add(1);
                violation.actual = violation.actual.max(actual);
            }
            return;
        }
        let index = self.resolved.cardinality_violations.len();
        self.cardinality_index.insert(key, index);
        self.resolved
            .cardinality_violations
            .push(CardinalityViolation {
                name: name.clone(),
                field: field.clone(),
                min,
                max,
                actual,
                count: 1,
                site,
            });
    }

    fn push_value_issue(
        &mut self,
        kind: ValueIssueKind,
        name: &Name,
        field: &Name,
        expected: &str,
        actual: &str,
        site: FileSpan,
    ) {
        let key = (
            kind as u8,
            name.clone(),
            field.clone(),
            expected.to_owned(),
            actual.to_owned(),
        );
        if let Some(index) = self.value_issue_index.get(&key) {
            if let Some(issue) = self.resolved.value_issues.get_mut(*index) {
                issue.count = issue.count.saturating_add(1);
            }
            return;
        }
        let index = self.resolved.value_issues.len();
        self.value_issue_index.insert(key, index);
        self.resolved.value_issues.push(ValueIssue {
            kind,
            name: name.clone(),
            field: field.clone(),
            expected: expected.to_owned(),
            actual: actual.to_owned(),
            count: 1,
            site,
        });
    }

    fn push_dlc(&mut self, name: &Name, dlc: &Name, site: FileSpan) {
        if !self.dlc_seen.insert((name.clone(), dlc.clone())) {
            return;
        }
        self.resolved.dlc_uses.push(DlcUse {
            name: name.clone(),
            dlc: dlc.clone(),
            site,
        });
    }
}

/// One walk over a lowered file.
pub(crate) struct Walker<'a> {
    schema: &'a Schema,
    index: &'a ContentDb,
    collector: &'a mut Collector,
    pass: Pass,
    guard: Clause,
    trees: &'a TreeConditions,
    file: FileId,
    relative: &'a Name,
    hir: &'a HirFile,
}

/// Immutable inputs shared by every walker of one resolution pass.
pub(crate) struct WalkerConfig<'a> {
    pub(crate) schema: &'a Schema,
    pub(crate) index: &'a ContentDb,
    pub(crate) pass: Pass,
    pub(crate) trees: &'a TreeConditions,
}

impl<'a> Walker<'a> {
    /// Creates a walker for one file.
    pub(crate) fn new(
        config: WalkerConfig<'a>,
        collector: &'a mut Collector,
        file: FileId,
        relative: &'a Name,
        hir: &'a HirFile,
    ) -> Self {
        Self {
            schema: config.schema,
            index: config.index,
            collector,
            pass: config.pass,
            guard: Clause::default(),
            trees: config.trees,
            file,
            relative,
            hir,
        }
    }

    /// Walks all top-level items.
    pub(crate) fn walk_items(
        &mut self,
        items: &[HirId],
        allowed: Option<&HashSet<Name>>,
        in_unknown: bool,
        guard: &Clause,
    ) {
        for &id in items {
            match self.hir.arena().node(id) {
                Some(HirNode::Statement(statement)) => {
                    self.walk_statement(id, statement, allowed, in_unknown, guard);
                }
                Some(HirNode::Block(_)) => self.walk_block(id, allowed, in_unknown, guard),
                Some(HirNode::Atom(_)) | None => {}
            }
        }
    }

    fn walk_block(
        &mut self,
        block: HirId,
        allowed: Option<&HashSet<Name>>,
        in_unknown: bool,
        guard: &Clause,
    ) {
        if guard::condition_block(self.hir.arena(), block) {
            self.walk_condition_items(block, allowed, in_unknown, guard);
        } else {
            self.walk_items(self.hir.arena().items(block), allowed, in_unknown, guard);
        }
    }

    /// Walks a trigger block that is an `AND` of its statements.
    ///
    /// Trigger evaluation short-circuits, so a statement is only reached when every earlier
    /// sibling held; those earlier conditions therefore guard its references too.
    fn walk_condition_items(
        &mut self,
        block: HirId,
        allowed: Option<&HashSet<Name>>,
        in_unknown: bool,
        guard: &Clause,
    ) {
        let ids: Vec<HirId> = self.hir.arena().items(block).to_vec();
        let mut accumulated = Clause::default();
        for id in ids {
            let child_guard = guard.merged(&accumulated);
            match self.hir.arena().node(id) {
                Some(HirNode::Statement(statement)) => {
                    let facts = guard::implied_when_true(self.hir, self.trees, statement);
                    self.walk_statement(id, statement, allowed, in_unknown, &child_guard);
                    accumulated = accumulated.merged(&facts);
                }
                Some(HirNode::Block(_)) => {
                    self.walk_block(id, allowed, in_unknown, &child_guard);
                }
                Some(HirNode::Atom(_)) | None => {}
            }
        }
    }

    /// Walks the alternatives of an `OR` block.
    ///
    /// An alternative is only evaluated when the earlier ones were false, which turns each
    /// earlier alternative into negative world facts for the later ones.
    fn walk_alternatives(
        &mut self,
        block: HirId,
        allowed: Option<&HashSet<Name>>,
        in_unknown: bool,
        guard: &Clause,
    ) {
        let ids: Vec<HirId> = self.hir.arena().items(block).to_vec();
        let mut negated = Clause::default();
        for id in ids {
            let child_guard = guard.merged(&negated);
            match self.hir.arena().node(id) {
                Some(HirNode::Statement(statement)) => {
                    let facts = guard::implied_when_false(self.hir, self.trees, statement);
                    self.walk_statement(id, statement, allowed, in_unknown, &child_guard);
                    negated = negated.merged(&facts);
                }
                Some(HirNode::Block(_)) => {
                    self.walk_block(id, allowed, in_unknown, &child_guard);
                }
                Some(HirNode::Atom(_)) | None => {}
            }
        }
    }

    /// Walks a definition body, folding its availability blocks into the body guard.
    ///
    /// The guard blocks themselves are walked with the inherited guard; every other child
    /// gets the facts the availability blocks imply, because the definition does not run
    /// unless they hold.
    pub(super) fn walk_definition_body(
        &mut self,
        block: HirId,
        allowed: Option<&HashSet<Name>>,
        in_unknown: bool,
        guard: &Clause,
    ) {
        let ids: Vec<HirId> = self.hir.arena().items(block).to_vec();
        let mut guarded = guard.clone();
        for &id in &ids {
            if let Some(HirNode::Statement(statement)) = self.hir.arena().node(id)
                && guard::definition_guard_field(statement)
                && let Some(block) = statement.block_id()
            {
                guarded = guarded.merged(&guard::block_guard(self.hir, self.trees, block));
            }
        }
        for id in ids {
            match self.hir.arena().node(id) {
                Some(HirNode::Statement(statement)) => {
                    let child_guard = if guard::definition_guard_field(statement) {
                        guard
                    } else {
                        &guarded
                    };
                    self.walk_statement(id, statement, allowed, in_unknown, child_guard);
                }
                Some(HirNode::Block(_)) => {
                    self.walk_block(id, allowed, in_unknown, &guarded);
                }
                Some(HirNode::Atom(_)) | None => {}
            }
        }
    }

    fn walk_if_items(
        &mut self,
        block: HirId,
        allowed: Option<&HashSet<Name>>,
        in_unknown: bool,
        outer_guard: &Clause,
        child_guard: &Clause,
    ) {
        for &id in self.hir.arena().items(block) {
            match self.hir.arena().node(id) {
                Some(HirNode::Statement(statement)) => {
                    let guard = if statement.key == "limit" {
                        outer_guard
                    } else {
                        child_guard
                    };
                    self.walk_statement(id, statement, allowed, in_unknown, guard);
                }
                Some(HirNode::Block(_)) => {
                    self.walk_block(id, allowed, in_unknown, child_guard);
                }
                Some(HirNode::Atom(_)) | None => {}
            }
        }
    }

    fn walk_statement(
        &mut self,
        id: HirId,
        statement: &HirStatement,
        allowed: Option<&HashSet<Name>>,
        in_unknown: bool,
        guard: &Clause,
    ) {
        self.guard = guard.clone();
        let span: Span = statement.span;

        if self.pass == Pass::Content {
            self.collect_calls(statement, allowed, in_unknown, span);
            self.collect_flag_usage(statement, span);
            self.collect_data_references(statement);
            self.check_call_cardinality(statement, span);
            self.check_definition_cardinality(statement, span);
            self.check_value_rules(statement, span);
            self.check_weights(statement, span);
            self.check_dlc_gate(id, statement, span);
        } else if matches!(statement.call, CallKind::Effect | CallKind::Trigger) {
            self.collect_tree_selection(statement);
        }

        let mut child_guard = guard.clone();
        let mut is_if = false;
        if matches!(statement.key.as_str(), "if" | "else_if")
            && let Some(condition) = guard::guard_from_if(self.hir, statement, self.trees)
        {
            child_guard = guard.merged(&condition);
            is_if = true;
        }

        if self.pass == Pass::Content
            && statement.context == HirContext::Data
            && statement.key == "focus_tree"
            && let Some(block) = statement.block_id()
        {
            self.walk_focus_tree(block, guard);
            return;
        }

        let Some(block) = statement.block_id() else {
            return;
        };
        let definition = self
            .collector
            .definition_types
            .contains_key(&(self.file, statement.start()));
        if self.pass == Pass::Content {
            let child_allowed = self.allowed_keys(statement);
            let child_in_unknown = in_unknown
                || (statement.call == CallKind::Unknown
                    && matches!(statement.context, HirContext::Effect | HirContext::Trigger));
            if is_if {
                self.walk_if_items(
                    block,
                    child_allowed.as_ref(),
                    child_in_unknown,
                    guard,
                    &child_guard,
                );
            } else if definition {
                self.walk_definition_body(
                    block,
                    child_allowed.as_ref(),
                    child_in_unknown,
                    &child_guard,
                );
            } else if guard::alternatives(statement) {
                self.walk_alternatives(
                    block,
                    child_allowed.as_ref(),
                    child_in_unknown,
                    &child_guard,
                );
            } else {
                self.walk_block(
                    block,
                    child_allowed.as_ref(),
                    child_in_unknown,
                    &child_guard,
                );
            }
        } else if is_if {
            self.walk_if_items(block, None, false, guard, &child_guard);
        } else if definition {
            self.walk_definition_body(block, None, false, &child_guard);
        } else if guard::alternatives(statement) {
            self.walk_alternatives(block, None, false, &child_guard);
        } else {
            self.walk_block(block, None, false, &child_guard);
        }
    }
}
