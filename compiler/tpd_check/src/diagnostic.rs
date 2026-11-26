//! Checker statistics, options and the report type.
//!
//! Diagnostics themselves are [`tpd_diag::Diagnostic`]; this module only adds what is
//! specific to a check run: the options, the per-code counts and the report container.

use std::collections::{BTreeMap, HashSet};

use tpd_diag::Severity;
use tpd_span::Name;

pub use tpd_diag::Diagnostic;

use crate::Code;

/// Options controlling a check run.
#[derive(Debug, Clone)]
pub struct CheckOptions {
    /// Promote every warning to an error and reject unknown calls.
    pub strict: bool,
    /// Enable argument shape checks (`TPD1004`).
    pub check_shapes: bool,
    /// Diagnostic codes promoted to errors.
    pub deny_codes: HashSet<Code>,
    /// Unknown call names accepted as intentional.
    pub allow_unknown: HashSet<Name>,
    /// Run the dataflow analysis and report `TPD4001`/`TPD4002`.
    pub analysis_dataflow: bool,
    /// Use the transitive call graph for `TPD3006` (instead of name-occurrence).
    pub analysis_dead_code: bool,
    /// Report `TPD3009` for DLC-gated symbols used without a `has_dlc` guard.
    pub analysis_dlc_gate: bool,
}

impl Default for CheckOptions {
    fn default() -> Self {
        Self {
            strict: false,
            check_shapes: false,
            deny_codes: HashSet::new(),
            allow_unknown: HashSet::new(),
            analysis_dataflow: false,
            analysis_dead_code: true,
            analysis_dlc_gate: false,
        }
    }
}

/// Counts produced by a check run.
#[derive(Debug, Clone, Default, Eq, PartialEq)]
pub struct CheckStats {
    /// Total errors.
    pub errors: usize,
    /// Total warnings.
    pub warnings: usize,
    /// Diagnostics without a stable code.
    pub uncoded: usize,
    /// Counts per diagnostic code.
    pub by_code: BTreeMap<Code, usize>,
}

/// Result of a check run.
#[derive(Debug, Clone, Default)]
pub struct CheckReport {
    /// Diagnostics sorted by file, byte start and code.
    pub diagnostics: Vec<Diagnostic>,
    /// Aggregated counts.
    pub stats: CheckStats,
}

impl CheckReport {
    /// True when any error-severity diagnostic exists.
    #[must_use]
    pub fn has_errors(&self) -> bool {
        self.stats.errors > 0
    }

    /// Diagnostics of one code.
    pub fn of_code(&self, code: Code) -> impl Iterator<Item = &Diagnostic> {
        self.diagnostics
            .iter()
            .filter(move |diagnostic| diagnostic.code == Some(code))
    }

    /// Keeps only diagnostics accepted by `predicate` and recomputes statistics.
    pub fn retain(&mut self, predicate: impl FnMut(&Diagnostic) -> bool) {
        self.diagnostics.retain(predicate);
        self.stats = summarize(&self.diagnostics);
    }
}

pub(crate) fn summarize(diagnostics: &[Diagnostic]) -> CheckStats {
    let mut stats = CheckStats::default();
    for diagnostic in diagnostics {
        match diagnostic.severity {
            Severity::Error => stats.errors = stats.errors.saturating_add(1),
            Severity::Warning => stats.warnings = stats.warnings.saturating_add(1),
        }
        match diagnostic.code {
            Some(code) => *stats.by_code.entry(code).or_insert(0) += 1,
            None => stats.uncoded = stats.uncoded.saturating_add(1),
        }
    }
    stats
}
