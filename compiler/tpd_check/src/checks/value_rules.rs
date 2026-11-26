//! Schema field/value rule violations.

use crate::code::Code;
use crate::diagnostic::Diagnostic;

use super::{Check, CheckContext};

#[derive(Debug, Clone, Copy)]
pub(super) struct ValueRules;

impl Check for ValueRules {
    fn run(&self, context: &CheckContext<'_>, diagnostics: &mut Vec<Diagnostic>) {
        for issue in &context.resolved.value_issues {
            let (code, message) = match issue.kind {
                tpd_resolve::ValueIssueKind::UnknownField => (
                    Code::UnknownField,
                    format!(
                        "{}: unknown field `{}` ({} occurrence(s))",
                        issue.name, issue.field, issue.count
                    ),
                ),
                tpd_resolve::ValueIssueKind::ValueType => (
                    Code::ValueType,
                    format!(
                        "{}: field `{}` expects {}, found `{}`",
                        issue.name, issue.field, issue.expected, issue.actual
                    ),
                ),
                tpd_resolve::ValueIssueKind::Weight => (
                    Code::Weight,
                    format!(
                        "{}: field `{}` expects a {}, found `{}`",
                        issue.name, issue.field, issue.expected, issue.actual
                    ),
                ),
            };
            diagnostics.push(Diagnostic::warning(code, message, issue.site));
        }
    }
}
