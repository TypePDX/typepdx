//! Effect/trigger scope checks.

use tpd_config::ScopeSet;
use tpd_hir::{CallKind, HirStatement};
use tpd_span::{FileSpan, Name, Span};

use super::Walker;

impl Walker<'_> {
    pub(super) fn check_scope(&mut self, statement: &HirStatement, lookup: &str, span: Span) {
        let Some(scope) = statement.scope.name() else {
            return;
        };
        let scope = scope.to_ascii_lowercase();
        if scope == "any" {
            return;
        }
        let scope_members = expand_scope(&scope);
        let Some(sets) = self.scope_sets(statement, lookup) else {
            return;
        };
        if sets.is_empty() {
            // A call without overloads has no scope restriction at all.
            return;
        }
        if matches!(self.scope_sets_accept(sets, &scope_members), Some(true)) {
            return;
        }
        // Cold path: the bitsets rejected the call or a scope token is not interned. Only
        // here does the violation message need the accepted-scope name list, and only here
        // does the old string comparison decide for hand-built schemas.
        let Some(accepted) = self.scope_violation_scopes(statement, lookup, &scope_members) else {
            return;
        };
        self.collector.push_violation(
            &statement.key,
            &Name::new(&scope),
            statement.call,
            accepted,
            FileSpan::new(self.file, span),
        );
    }

    /// Accepted scope sets of every overload of the called effect or trigger.
    fn scope_sets(&self, statement: &HirStatement, lookup: &str) -> Option<&[ScopeSet]> {
        let index = self.schema.index();
        match statement.call {
            CallKind::Effect => index.effect_scopes(lookup),
            CallKind::Trigger => index.trigger_scopes(lookup),
            _ => None,
        }
    }

    /// Bitset verdict for the current scope annotation.
    ///
    /// `Some(true)` accepts, `Some(false)` rejects and `None` means a member has no
    /// [`tpd_config::ScopeId`], so the string fallback has to decide.
    fn scope_sets_accept(&self, sets: &[ScopeSet], members: &[Name]) -> Option<bool> {
        let index = self.schema.index();
        let mut accepted = ScopeSet::empty();
        for set in sets {
            // A missing annotation and the literal `any` both expand to the universal set.
            if *set == ScopeSet::any() {
                return Some(true);
            }
            accepted = accepted.union(*set);
        }
        for member in members {
            let id = index.scope_id(member.as_str())?;
            if !index.scope_accepts(accepted, id) {
                return Some(false);
            }
        }
        Some(true)
    }

    /// String fallback and violation message source.
    ///
    /// Returns the accepted scope names when the old string comparison reports a violation;
    /// both the decision and the message stay exactly as before the typed index existed.
    fn scope_violation_scopes(
        &self,
        statement: &HirStatement,
        lookup: &str,
        scope_members: &[Name],
    ) -> Option<Vec<Name>> {
        let accepted = self.accepted_scopes(statement, lookup);
        if accepted.is_empty() || accepted.iter().any(|candidate| candidate.as_str() == "any") {
            return None;
        }
        let index = self.schema.index();
        let accepted_by_hierarchy = |member: &Name| {
            accepted
                .iter()
                .any(|candidate| candidate.as_str().eq_ignore_ascii_case(member.as_str()))
                || index
                    .super_scope_names(member.as_str())
                    .iter()
                    .any(|parent| {
                        accepted.iter().any(|candidate| {
                            candidate.as_str().eq_ignore_ascii_case(parent.as_str())
                        })
                    })
        };
        let all_accepted = scope_members.iter().all(accepted_by_hierarchy);
        (!all_accepted).then_some(accepted)
    }

    fn accepted_scopes(&self, statement: &HirStatement, lookup: &str) -> Vec<Name> {
        let mut scopes: Vec<Name> = Vec::new();
        match statement.call {
            CallKind::Effect => {
                for overload in self.schema.effects.get(lookup).into_iter().flatten() {
                    scopes.extend(overload.scopes.iter().cloned());
                }
            }
            CallKind::Trigger => {
                for overload in self.schema.triggers.get(lookup).into_iter().flatten() {
                    scopes.extend(overload.scopes.iter().cloned());
                }
            }
            _ => {}
        }
        let mut expanded: Vec<Name> = scopes
            .iter()
            .flat_map(|scope| expand_scope(&scope.as_str().to_ascii_lowercase()))
            .collect();
        expanded.sort_by(|left, right| left.as_str().cmp(right.as_str()));
        expanded.dedup();
        expanded
    }
}

fn expand_scope(scope: &str) -> Vec<Name> {
    let trimmed = scope.trim();
    if let Some(inner) = trimmed
        .strip_prefix('{')
        .and_then(|inner| inner.strip_suffix('}'))
    {
        return inner
            .split_whitespace()
            .map(|member| Name::new(member.to_ascii_lowercase()))
            .filter(|member| !member.is_empty())
            .collect();
    }
    vec![Name::new(trimmed.to_ascii_lowercase())]
}
