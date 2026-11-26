//! Individual checks.
//!
//! Every check implements [`Check`] and receives a shared [`CheckContext`]. The registry in
//! [`registry`] is the single list of analyses the checker runs; adding a check means adding
//! a type and one entry, not threading another flag through the driver.
//!
//! The check bodies live one per submodule; this module only owns the shared inputs, the
//! trait and the report order.

use tpd_config::Schema;
use tpd_index::ContentDb;
use tpd_project::{LayerKind, Project, WorldSpace};
use tpd_resolve::ResolvedProject;
use tpd_span::{FileId, FileSpan};

use crate::diagnostic::{CheckOptions, Diagnostic};

mod cardinality;
mod dlc_gating;
mod duplicates;
mod event_namespaces;
mod flags;
mod focus_graph;
mod guard_domination;
mod localisation;
mod references;
mod scopes;
mod shapes;
mod unknown_calls;
mod unused_scripted;
mod value_rules;

use self::cardinality::CardinalityFields;
use self::dlc_gating::DlcGating;
use self::duplicates::Duplicates;
use self::event_namespaces::EventNamespaces;
use self::flags::{UndefinedFlags, UnusedFlags};
use self::focus_graph::FocusGraph;
use self::guard_domination::GuardDomination;
use self::localisation::LocalisationCoverage;
use self::references::References;
use self::scopes::ScopeViolations;
use self::shapes::ShapeViolations;
use self::unknown_calls::UnknownCalls;
use self::unused_scripted::UnusedScripted;
use self::value_rules::ValueRules;

/// Shared inputs for every check.
pub struct CheckContext<'a> {
    /// Loaded project.
    pub project: &'a Project,
    /// Generated schema.
    pub schema: &'a Schema,
    /// Content index.
    pub index: &'a ContentDb,
    /// Resolution result.
    pub resolved: &'a ResolvedProject,
    /// World configuration space, when the caller built one.
    pub world: Option<&'a WorldSpace>,
    /// Check options.
    pub options: &'a CheckOptions,
}

impl CheckContext<'_> {
    /// Project-relative path of a diagnostic site.
    pub(crate) fn relative(&self, site: FileSpan) -> &str {
        self.project
            .files()
            .get(site.file)
            .map_or("", |file| file.relative.as_str())
    }

    /// True when the file is provided by a mod layer.
    pub(crate) fn is_mod(&self, file: FileId) -> bool {
        self.project
            .files()
            .get(file)
            .and_then(|entry| self.project.layer_kind(entry.layer))
            .is_some_and(|kind| kind == LayerKind::Mod)
    }
}

/// One analysis over a resolved project.
pub trait Check {
    /// Runs the check and appends diagnostics.
    fn run(&self, context: &CheckContext<'_>, diagnostics: &mut Vec<Diagnostic>);
}

/// The checks the driver runs, in report order.
pub fn registry() -> &'static [&'static dyn Check] {
    &[
        &UnknownCalls as &dyn Check,
        &ScopeViolations,
        &ShapeViolations,
        &CardinalityFields,
        &ValueRules,
        &References,
        &Duplicates,
        &EventNamespaces,
        &LocalisationCoverage,
        &FocusGraph,
        &UnusedScripted,
        &UnusedFlags,
        &UndefinedFlags,
        &GuardDomination,
        &DlcGating,
        &crate::dataflow::Dataflow,
    ]
}
