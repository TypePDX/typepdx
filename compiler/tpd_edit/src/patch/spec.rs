use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tpd_span::Name;

use crate::error::EditError;

/// Patch operation.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PatchOp {
    /// Add child statements that are missing.
    Merge,
    /// Append child statements unconditionally.
    Extend,
    /// Replace the value of the target statement.
    Replace,
    /// Delete the target statement.
    Remove,
}

impl PatchOp {
    /// Short label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Merge => "merge",
            Self::Extend => "extend",
            Self::Replace => "replace",
            Self::Remove => "remove",
        }
    }
}

/// One patch declaration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Patch {
    /// File glob relative to the project roots (`common/ideas/*.txt`).
    pub target: String,
    /// Key path inside the file, e.g. `["ideas", "country", "GER_my_idea"]`.
    #[serde(default)]
    pub path: Vec<String>,
    /// Optional `id = ...` discriminator for ambiguous paths.
    #[serde(default)]
    pub id: Option<String>,
    /// Operation.
    pub op: PatchOp,
    /// PDX text for the operation: block content for `merge`/`extend`, a value for `replace`.
    #[serde(default)]
    pub value: Option<String>,
    /// Human-readable description.
    #[serde(default)]
    pub description: Option<String>,
}

/// A set of patches loaded from a JSON spec.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PatchSpec {
    /// Patches in application order.
    #[serde(default)]
    pub patches: Vec<Patch>,
}

impl PatchSpec {
    /// Reads a spec from a JSON file.
    ///
    /// # Errors
    ///
    /// Fails when the file cannot be read or parsed.
    pub fn from_path(path: &Path) -> Result<Self, EditError> {
        let text = std::fs::read_to_string(path).map_err(|source| EditError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        serde_json::from_str(&text).map_err(|source| EditError::Json {
            path: path.to_path_buf(),
            source,
        })
    }
}

/// Status of a single applied patch.
#[derive(Debug, Clone, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PatchStatus {
    /// Patch changed the file.
    Applied,
    /// Patch matched but had nothing to change.
    Unchanged,
    /// Patch could not be applied; message explains why.
    Failed(String),
}

/// One result row.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PatchAction {
    /// Patch index in the spec.
    pub patch: usize,
    /// Operation.
    pub op: PatchOp,
    /// Matched file (project-relative).
    pub file: Name,
    /// Rendered key path (`<file>` when empty).
    pub path: String,
    /// Status.
    pub status: PatchStatus,
}

/// Result of applying a spec.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PatchReport {
    /// Per-patch results.
    pub actions: Vec<PatchAction>,
    /// Files written (project-relative).
    pub written: Vec<Name>,
    /// General errors.
    pub errors: Vec<String>,
}

impl PatchReport {
    /// True when any patch failed.
    #[must_use]
    pub fn has_failures(&self) -> bool {
        !self.errors.is_empty()
            || self
                .actions
                .iter()
                .any(|action| matches!(action.status, PatchStatus::Failed(_)))
    }
}

/// Options for applying a spec.
#[derive(Debug, Clone)]
pub struct PatchOptions {
    /// Output directory mirroring the project-relative layout.
    pub out_dir: PathBuf,
    /// Format resulting files with the canonical formatter.
    pub format: bool,
    /// Report only; do not write files.
    pub dry_run: bool,
}
