//! Effect/trigger scope violations.

use tpd_span::Name;

use crate::code::Code;
use crate::diagnostic::Diagnostic;
use crate::rules;

use super::{Check, CheckContext};

#[derive(Debug, Clone, Copy)]
pub(super) struct ScopeViolations;

impl Check for ScopeViolations {
    fn run(&self, context: &CheckContext<'_>, diagnostics: &mut Vec<Diagnostic>) {
        for violation in &context.resolved.scope_violations {
            if context
                .relative(violation.site)
                .starts_with(rules::ABILITY_PATH_PREFIX)
            {
                continue;
            }
            let accepted = if violation.accepted_scopes.is_empty() {
                "none".to_owned()
            } else {
                violation
                    .accepted_scopes
                    .iter()
                    .take(4)
                    .map(Name::as_str)
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            diagnostics.push(Diagnostic::warning(
                Code::ScopeMismatch,
                format!(
                    "`{}` is not valid in scope `{}` (accepted: {accepted})",
                    violation.name, violation.scope
                ),
                violation.site,
            ));
        }
    }
}
