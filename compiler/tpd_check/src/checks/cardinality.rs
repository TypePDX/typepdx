//! Definition block field cardinality violations.

use crate::code::Code;
use crate::diagnostic::Diagnostic;

use super::{Check, CheckContext};

#[derive(Debug, Clone, Copy)]
pub(super) struct CardinalityFields;

impl Check for CardinalityFields {
    fn run(&self, context: &CheckContext<'_>, diagnostics: &mut Vec<Diagnostic>) {
        for violation in &context.resolved.cardinality_violations {
            let expected = match violation.max {
                Some(max) => format!("{}..{max}", violation.min),
                None => format!("{}..inf", violation.min),
            };
            diagnostics.push(Diagnostic::warning(
                Code::CardinalityViolation,
                format!(
                    "{}: field `{}` occurs {} time(s), expected {expected} ({} block(s))",
                    violation.name, violation.field, violation.actual, violation.count
                ),
                violation.site,
            ));
        }
    }
}
