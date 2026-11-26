//! Dataflow checks integrated into the checker registry.
//!
//! The facts themselves are collected by `tpd_resolve` with the rest of the resolution; this
//! module only maps their issues onto checker diagnostics so that suppression comments,
//! `--deny dataflow`, strict mode and the report pipeline apply to `TPD4001`/`TPD4002` like
//! to every other code. It runs only when [`CheckOptions::analysis_dataflow`] is set
//! (explicit `--analysis dataflow` or a `--deny` entry selecting the dataflow group).

use tpd_resolve::{DataflowCode, analyze_dataflow};

use crate::checks::{Check, CheckContext};
use crate::code::Code;
use crate::diagnostic::Diagnostic;

/// Dataflow checks.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Dataflow;

impl Check for Dataflow {
    fn run(&self, context: &CheckContext<'_>, diagnostics: &mut Vec<Diagnostic>) {
        if !context.options.analysis_dataflow {
            return;
        }
        let Ok(report) = analyze_dataflow(context.project, context.schema, context.index) else {
            return;
        };
        for issue in &report.issues {
            let code = match issue.code {
                DataflowCode::TempVariableReadBeforeWrite => Code::TempVariableRead,
                DataflowCode::EventTargetReadBeforeSave => Code::EventTargetRead,
            };
            diagnostics.push(Diagnostic::warning(code, issue.message.clone(), issue.site));
        }
    }
}
