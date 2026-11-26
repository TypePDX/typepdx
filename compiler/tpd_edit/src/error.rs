//! Errors produced by editing operations.

use std::path::PathBuf;

use thiserror::Error;

/// Failure applying patches or generating files.
#[derive(Debug, Error)]
pub enum EditError {
    /// A project or spec file could not be read.
    #[error("cannot read `{}`: {source}", path.display())]
    Io {
        /// Absolute path.
        path: PathBuf,
        /// Underlying I/O error.
        #[source]
        source: std::io::Error,
    },
    /// A JSON spec could not be parsed.
    #[error("invalid spec `{}`: {source}", path.display())]
    Json {
        /// Spec path.
        path: PathBuf,
        /// Underlying JSON error.
        #[source]
        source: serde_json::Error,
    },
    /// A source document has syntax errors.
    #[error("`{path}` contains syntax errors")]
    Syntax {
        /// Project-relative file.
        path: String,
    },
    /// A patch target path could not be resolved.
    #[error("patch path `{path}` not found")]
    PathNotFound {
        /// Rendered key path.
        path: String,
    },
    /// A patch target path is ambiguous.
    #[error("patch path `{path}` is ambiguous ({candidates} candidates); add an `id`")]
    AmbiguousPath {
        /// Rendered key path.
        path: String,
        /// Number of matching statements.
        candidates: usize,
    },
    /// The target of a merge/extend has no block.
    #[error("patch path `{path}` has no block")]
    NotABlock {
        /// Rendered key path.
        path: String,
    },
    /// A patch or generated value is not valid PDX.
    #[error("invalid generated value `{value}`")]
    InvalidValue {
        /// Offending snippet.
        value: String,
    },
    /// A state delta references a state that is not part of the project.
    #[error("state delta: state id {state} not found in project")]
    StateNotFound {
        /// Missing state id.
        state: u32,
    },
    /// Generated output failed to parse.
    #[error("generated output for `{path}` does not parse")]
    GeneratedInvalid {
        /// Project-relative output path.
        path: String,
    },
    /// Writing a generated file failed.
    #[error("cannot write `{}`: {source}", path.display())]
    Write {
        /// Absolute output path.
        path: PathBuf,
        /// Underlying I/O error.
        #[source]
        source: std::io::Error,
    },
    /// A rename target does not exist in the project.
    #[error("rename target `{name}` is not defined")]
    RenameTargetNotFound {
        /// Requested name.
        name: String,
    },
    /// A rename target would collide with an existing definition.
    #[error("rename target `{name}` already exists")]
    RenameConflict {
        /// Requested name.
        name: String,
    },
    /// Generic editing failure.
    #[error("{0}")]
    Message(String),
}
