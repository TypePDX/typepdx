//! Name resolution and reference collection for a loaded project.
//!
//! The resolver walks the typed HIR of every project script file and produces:
//!
//! - **unknown calls** in effect/trigger contexts (keys that are neither built-in nor
//!   scripted functions, filtered for scope constructs and data keys);
//! - **scope violations** where the current statically known scope is accepted by no schema
//!   overload;
//! - **references** found while walking CWTools argument shapes (`<idea>`, `<focus>`,
//!   `<event.country_event>`, `enum[...]`, `scope[state]`, ...) plus a few data-level
//!   references (`relative_position_id`, `prerequisite.focus`);
//! - **focus graph nodes**, **flag usage**, **argument shape violations** and **definition
//!   availability conditions** derived from focus-tree selection guards.
//!
//! References are deduplicated per kind, target and guard with occurrence counts, so the
//! checker validates existence once and still reports where the first use was.
//!
//! The same walk also owns the scripted call graph ([`callgraph`]) and variable/event-target
//! dataflow ([`dataflow`]) facts: they are derived from the resolved HIR and share its
//! stage-scoped syntax trees, so they live next to resolution instead of re-reading the
//! project in a separate analysis crate.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod callgraph;
mod data;
mod dataflow;
mod guard;
mod resolver;
mod shape;
mod types;
mod util;
mod walk;

pub use callgraph::{
    CallGraphEdge, CallGraphNode, CallGraphReport, CallableKind, build_call_graph,
    build_call_graph_cached,
};
pub use dataflow::{
    DataflowCode, DataflowFacts, DataflowIssue, DataflowReport, VarOp, VarUse, analyze_dataflow,
    analyze_dataflow_cached,
};
pub use resolver::{
    ResolveError, resolve_project, resolve_project_cached, resolve_project_filtered,
};
pub use types::{
    CardinalityViolation, DefinitionCondition, DlcUse, FlagKey, FlagKind, FlagRead, FlagWrite,
    FocusNode, RefKind, Reference, ResolveStats, ResolvedProject, ScopeViolation, ShapeActual,
    ShapeExpectation, ShapeViolation, UnknownCall, ValueIssue, ValueIssueKind,
};
