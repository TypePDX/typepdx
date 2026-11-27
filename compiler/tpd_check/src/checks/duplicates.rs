//! Duplicate definition detection.

use crate::code::Code;
use crate::diagnostic::Diagnostic;

use super::{Check, CheckContext};

#[derive(Debug, Clone, Copy)]
pub(super) struct Duplicates;

impl Check for Duplicates {
    fn run(&self, context: &CheckContext<'_>, diagnostics: &mut Vec<Diagnostic>) {
        for duplicate in &context.index.duplicates {
            diagnostics.push(Diagnostic::warning(
                Code::DuplicateDefinition,
                format!(
                    "duplicate {} `{}` (first defined at {} byte {})",
                    duplicate.type_name,
                    duplicate.name,
                    context.relative(duplicate.first.site),
                    duplicate.first.site.span.start()
                ),
                duplicate.duplicate.site,
            ));
        }
    }
}
