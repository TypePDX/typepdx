//! Errors produced while loading CWTools configuration.

use std::path::PathBuf;

use thiserror::Error;
use tpd_span::Name;

/// Failure loading a CWTools config tree.
#[derive(Debug, Error)]
pub enum ConfigError {
    /// A `.cwt` file could not be read.
    #[error("cannot read CWT config `{path}`: {source}")]
    Io {
        /// Absolute path as passed to the filesystem.
        path: PathBuf,
        /// Underlying I/O error.
        #[source]
        source: std::io::Error,
    },
    /// One or more `.cwt` files contain syntax errors.
    #[error("{count} CWT config file(s) contain syntax errors (first: `{first}`)")]
    SyntaxErrors {
        /// Number of files with syntax errors.
        count: usize,
        /// Root-relative name of the first failing file.
        first: Name,
    },
    /// A pin file is not valid TOML.
    #[error("invalid CWTools pin file `{}`: {source}", path.display())]
    Toml {
        /// Path of the pin file.
        path: PathBuf,
        /// Underlying TOML error.
        #[source]
        source: toml::de::Error,
    },
}
