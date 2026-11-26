//! DLC gating checks.

use crate::code::Code;
use crate::diagnostic::Diagnostic;

use super::{Check, CheckContext};

#[derive(Debug, Clone, Copy)]
pub(super) struct DlcGating;

impl Check for DlcGating {
    fn run(&self, context: &CheckContext<'_>, diagnostics: &mut Vec<Diagnostic>) {
        if !context.options.analysis_dlc_gate {
            return;
        }
        for usage in &context.resolved.dlc_uses {
            diagnostics.push(Diagnostic::warning(
                Code::DlcWithoutGuard,
                format!(
                    "`{}` requires DLC `{}`, but no `has_dlc` guard covers this call",
                    usage.name, usage.dlc
                ),
                usage.site,
            ));
        }
    }
}
