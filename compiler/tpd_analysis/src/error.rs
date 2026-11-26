//! Errors produced by analyses.

use std::path::PathBuf;

use thiserror::Error;

/// Failure reading a project file during analysis.
#[derive(Debug, Error)]
pub enum AnalysisError {
    /// A project file could not be read.
    #[error("cannot read project file `{}`: {source}", path.display())]
    Io {
        /// Absolute path.
        path: PathBuf,
        /// Underlying I/O error.
        #[source]
        source: std::io::Error,
    },
}
