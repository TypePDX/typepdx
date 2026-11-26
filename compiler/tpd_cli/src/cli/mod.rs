//! clap command-line definition.
//!
//! `global` holds the top-level [`Cli`], `project` the options shared by project-loading
//! commands, and `commands` the per-subcommand argument types.

mod commands;
mod global;
mod project;

pub use commands::*;
pub use global::{Cli, CliCommand};
pub use project::ProjectArgs;
