//! Fatal CLI errors.
//!
//! Commands return an exit code for "ran to completion with findings"; [`CliError`] is for
//! conditions that prevent the command from running (exit code 2).

use std::path::PathBuf;

use thiserror::Error;

/// A condition that prevents a command from running.
#[derive(Debug, Error)]
pub enum CliError {
    /// Invalid argument combination or value.
    #[error("{0}")]
    Usage(String),
    /// A file could not be read.
    #[error("cannot read `{}`: {source}", path.display())]
    Io {
        /// Absolute or user-provided path.
        path: PathBuf,
        /// Underlying error.
        #[source]
        source: std::io::Error,
    },
    /// A file could not be written.
    #[error("cannot write `{}`: {source}", path.display())]
    Write {
        /// Absolute or user-provided path.
        path: PathBuf,
        /// Underlying error.
        #[source]
        source: std::io::Error,
    },
    /// JSON input could not be parsed.
    #[error("invalid JSON in `{}`: {source}", path.display())]
    Json {
        /// Input path.
        path: PathBuf,
        /// Underlying error.
        #[source]
        source: serde_json::Error,
    },
    /// JSON output could not be serialised.
    #[error("cannot serialise report: {0}")]
    Serialize(#[from] serde_json::Error),
    /// Project loading failed.
    #[error("{0}")]
    Project(#[from] tpd_project::ProjectError),
    /// Schema loading or generation failed.
    #[error("{0}")]
    Config(#[from] tpd_config::ConfigError),
    /// Indexing failed.
    #[error("{0}")]
    Index(#[from] tpd_index::IndexError),
    /// Resolution failed.
    #[error("{0}")]
    Resolve(#[from] tpd_resolve::ResolveError),
    /// Analysis failed.
    #[error("{0}")]
    Analysis(#[from] tpd_analysis::AnalysisError),
    /// A session stage failed.
    #[error("{0}")]
    Session(#[from] tpd_session::SessionError),
    /// Editing failed.
    #[error("{0}")]
    Edit(#[from] tpd_edit::EditError),
    /// Language compilation failed to run.
    #[error("{0}")]
    Lang(#[from] tpd_lang::CompileError),
}

impl CliError {
    /// Builds a usage error.
    #[must_use]
    pub fn usage(message: impl Into<String>) -> Self {
        Self::Usage(message.into())
    }

    /// Exit code for this error (always a runtime failure).
    #[must_use]
    pub const fn exit_code(&self) -> u8 {
        2
    }
}
