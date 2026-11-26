//! Diagnostics and analysis checks for resolved TypePDX projects.
//!
//! [`check`] runs a fixed registry of [`checks::Check`] implementations over the resolver's
//! output, then applies the severity policy: in-file suppression comments first, then
//! `--deny` promotions, then `--strict` promotion of everything. Diagnostics are sorted and
//! counted deterministically.
//!
//! The checker is deterministic and side-effect free; rendering and exit codes belong to the
//! CLI.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod checks;
mod code;
mod dataflow;
mod diagnostic;
mod rules;
mod suppression;
mod text;

pub use checks::{Check, CheckContext, registry};
pub use code::{Code, DIAGNOSTIC_GROUPS, DenyError, expand_deny_codes};
pub use diagnostic::{CheckOptions, CheckReport, CheckStats, Diagnostic};

use tpd_config::Schema;
use tpd_diag::Severity;
use tpd_index::ContentDb;
use tpd_project::{Project, WorldSpace};
use tpd_resolve::ResolvedProject;

/// Runs all checks over a resolved project.
///
/// Suppression comments are applied before the severity policy. `--deny` promotions are
/// applied next and `--strict` last, matching the documented precedence.
#[must_use]
pub fn check(
    project: &Project,
    schema: &Schema,
    index: &ContentDb,
    resolved: &ResolvedProject,
    options: &CheckOptions,
    world: Option<&WorldSpace>,
) -> CheckReport {
    let context = CheckContext {
        project,
        schema,
        index,
        resolved,
        world,
        options,
    };
    let mut diagnostics = Vec::new();
    for check in checks::registry() {
        check.run(&context, &mut diagnostics);
    }

    suppression::apply(project, &mut diagnostics);

    if !options.deny_codes.is_empty() {
        for diagnostic in &mut diagnostics {
            if diagnostic
                .code
                .is_some_and(|code| options.deny_codes.contains(&code))
            {
                diagnostic.severity = Severity::Error;
            }
        }
    }
    if options.strict {
        for diagnostic in &mut diagnostics {
            diagnostic.severity = Severity::Error;
        }
    }

    diagnostics.sort_by(|left, right| left.sort_key().cmp(&right.sort_key()));
    let stats = diagnostic::summarize(&diagnostics);
    CheckReport { diagnostics, stats }
}
