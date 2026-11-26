//! Errors produced while indexing a project.

use std::path::PathBuf;

use thiserror::Error;

/// Failure reading a file selected for extraction.
#[derive(Debug, Error)]
pub enum IndexError {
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
