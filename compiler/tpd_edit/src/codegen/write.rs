use std::path::{Path, PathBuf};

use tpd_project::Project;
use tpd_span::Name;

use crate::error::EditError;
use crate::ir::quote_atom;

use super::generators::generators;
use super::spec::CodegenSpec;

/// One generated file.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct GeneratedFile {
    /// Output path relative to the codegen output directory.
    pub path: PathBuf,
    /// File contents.
    pub contents: String,
    /// Generator that produced it.
    pub generator: Name,
}

impl GeneratedFile {
    /// Creates a generated file.
    #[must_use]
    pub fn new(generator: impl Into<Name>, path: impl Into<PathBuf>, contents: String) -> Self {
        Self {
            path: path.into(),
            contents,
            generator: generator.into(),
        }
    }
}

/// A code generator driven by a [`CodegenSpec`].
pub trait Generator {
    /// Stable generator name used by `--only`.
    fn name(&self) -> &'static str;

    /// Produces files for a spec and project.
    ///
    /// # Errors
    ///
    /// Fails on unreadable inputs or invalid configuration.
    fn generate(
        &self,
        spec: &CodegenSpec,
        project: &Project,
    ) -> Result<Vec<GeneratedFile>, EditError>;
}

/// Runs every generator.
///
/// # Errors
///
/// Propagates generator failures.
pub fn generate_all(
    spec: &CodegenSpec,
    project: &Project,
) -> Result<Vec<GeneratedFile>, EditError> {
    generate_selected(spec, project, &[])
}

/// Runs the selected generators (`only` empty means all).
///
/// # Errors
///
/// Propagates generator failures.
pub fn generate_selected(
    spec: &CodegenSpec,
    project: &Project,
    only: &[String],
) -> Result<Vec<GeneratedFile>, EditError> {
    let mut files = Vec::new();
    for generator in generators() {
        if !only.is_empty() && !only.iter().any(|name| name == generator.name()) {
            continue;
        }
        files.extend(generator.generate(spec, project)?);
    }
    Ok(files)
}

/// Result of writing generated files.
#[derive(Debug, Clone, Default, Eq, PartialEq)]
pub struct CodegenReport {
    /// Files produced.
    pub files: Vec<GeneratedFile>,
    /// Files written to disk.
    pub written: Vec<PathBuf>,
    /// Files whose existing contents differ (check mode).
    pub mismatched: Vec<PathBuf>,
}

impl CodegenReport {
    /// True when check mode found no differences.
    #[must_use]
    pub fn is_clean(&self) -> bool {
        self.mismatched.is_empty()
    }

    /// Pretty JSON summary.
    ///
    /// # Errors
    ///
    /// Returns the serialisation error.
    pub fn to_json_pretty(&self) -> serde_json::Result<String> {
        let files: Vec<serde_json::Value> = self
            .files
            .iter()
            .map(|file| {
                serde_json::json!({
                    "path": file.path.to_string_lossy(),
                    "generator": file.generator,
                    "bytes": file.contents.len(),
                })
            })
            .collect();
        let summary = serde_json::json!({
            "files": files,
            "written": self.written.iter().map(|path| path.to_string_lossy()).collect::<Vec<_>>(),
            "mismatched": self.mismatched.iter().map(|path| path.to_string_lossy()).collect::<Vec<_>>(),
        });
        serde_json::to_string_pretty(&summary)
    }
}

/// Writes generated files under `out_dir`.
///
/// In `check` mode nothing is written; differing files are recorded as mismatched.
///
/// # Errors
///
/// Fails when a directory or file cannot be created.
pub fn write_generated(
    files: Vec<GeneratedFile>,
    out_dir: &Path,
    check: bool,
) -> Result<CodegenReport, EditError> {
    let mut report = CodegenReport {
        files: files.clone(),
        ..CodegenReport::default()
    };
    for file in files {
        let target = out_dir.join(&file.path);
        if check {
            match std::fs::read_to_string(&target) {
                Ok(existing) => {
                    if existing != file.contents {
                        report.mismatched.push(file.path.clone());
                    }
                }
                Err(_) => report.mismatched.push(file.path.clone()),
            }
            continue;
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|source| EditError::Write {
                path: parent.to_path_buf(),
                source,
            })?;
        }
        std::fs::write(&target, &file.contents).map_err(|source| EditError::Write {
            path: target.clone(),
            source,
        })?;
        report.written.push(file.path);
    }
    Ok(report)
}

/// Quotes an atom when the renderer would split it; exposed for embedders.
#[must_use]
pub fn atom_text(value: &str) -> String {
    quote_atom(value)
}
