//! Argument shape mismatches.

use std::collections::HashMap;

use tpd_resolve::{ShapeActual, ShapeExpectation};
use tpd_span::Name;

use crate::code::Code;
use crate::diagnostic::Diagnostic;

use super::{Check, CheckContext};

#[derive(Debug, Clone, Copy)]
pub(super) struct ShapeViolations;

impl Check for ShapeViolations {
    fn run(&self, context: &CheckContext<'_>, diagnostics: &mut Vec<Diagnostic>) {
        if !context.options.check_shapes {
            return;
        }
        let mut seen: HashMap<(Name, ShapeExpectation, ShapeActual), (usize, usize)> =
            HashMap::new();
        for violation in &context.resolved.shape_violations {
            let key = (violation.name.clone(), violation.expected, violation.actual);
            if let Some((index, count)) = seen.get(&key).copied() {
                let total = count.saturating_add(violation.count);
                if let Some(diagnostic) = diagnostics.get_mut(index) {
                    diagnostic.message =
                        shape_message(&violation.name, violation.expected, violation.actual, total);
                }
                seen.insert(key, (index, total));
                continue;
            }
            let index = diagnostics.len();
            let count = violation.count;
            diagnostics.push(Diagnostic::warning(
                Code::ShapeMismatch,
                shape_message(&violation.name, violation.expected, violation.actual, count),
                violation.site,
            ));
            seen.insert(key, (index, count));
        }
    }
}

fn shape_message(
    name: &Name,
    expected: ShapeExpectation,
    actual: ShapeActual,
    count: usize,
) -> String {
    let missing = if actual == ShapeActual::Missing {
        ", got no value"
    } else {
        ""
    };
    format!(
        "`{name}` expects {}{missing} ({count} occurrence(s))",
        expected.as_str()
    )
}
