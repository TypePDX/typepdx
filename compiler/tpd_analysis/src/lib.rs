//! Static analyses on top of the typed HIR and the content index.
//!
//! - [`jump`]: stable dispatch ids for every script-visible symbol, with a deterministic
//!   digest used by CI;
//! - [`cfg`]: basic-block control-flow graphs for effect bodies, exportable as DOT/JSON;
//! - [`reach`]: focus reachability over `prerequisite` edges.
//!
//! Scripted call-graph and dataflow facts are collected by `tpd_resolve` alongside the
//! resolution they derive from; this crate holds the analyses that need whole-project or
//! per-file structure on their own.
//!
//! All analyses are read-only: they borrow the loaded project and never mutate files.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

pub mod cfg;
pub mod jump;
pub mod reach;

mod error;
mod util;

pub use cfg::{BasicBlock, BlockKind, CfgStatement, Edge, EdgeKind, Graph, build_cfg};
pub use error::AnalysisError;
pub use jump::{JUMP_TABLE_VERSION, JumpEntry, JumpKind, JumpTable, JumpTableSummary};
pub use reach::{FocusInfo, FocusReachability, focus_reachability};
