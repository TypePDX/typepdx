//! Errors produced while loading a project.

use std::path::PathBuf;

use thiserror::Error;

use crate::descriptor::DescriptorError;

/// Failure loading a game/mod project.
#[derive(Debug, Error)]
pub enum ProjectError {
    /// The game installation could not be found.
    #[error("could not locate Hearts of Iron IV; pass --game or set HOI4_DIR")]
    GameNotFound,
    /// The given directory is not a Hearts of Iron IV root.
    #[error("`{}` does not look like a Hearts of Iron IV installation (missing common/ or events/)", path.display())]
    InvalidGameRoot {
        /// The rejected directory.
        path: PathBuf,
    },
    /// A mod path does not exist.
    #[error("mod path does not exist: `{}`", path.display())]
    ModPathMissing {
        /// The rejected path.
        path: PathBuf,
    },
    /// A descriptor file does not resolve to a mod root.
    #[error("no mod root found for descriptor `{}`", path.display())]
    ModRootNotFound {
        /// The descriptor path.
        path: PathBuf,
    },
    /// A mod descriptor could not be read or parsed.
    #[error(transparent)]
    Descriptor(#[from] DescriptorError),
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
