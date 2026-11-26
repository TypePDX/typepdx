use std::collections::{BTreeSet, HashMap};

use tpd_project::Project;
use tpd_span::Name;
use tpd_syntax::{AstNode, SourceFile, parse_pdx};

use crate::error::EditError;

use super::engine::{apply_one, glob_match};
use super::spec::{Patch, PatchAction, PatchOptions, PatchReport, PatchSpec, PatchStatus};

/// Applies all patches of a spec to the overlay-resolved project.
///
/// # Errors
///
/// Fails on unreadable project files or write errors; per-patch problems are recorded in
/// the report.
pub fn apply_patches(
    project: &Project,
    spec: &PatchSpec,
    options: &PatchOptions,
) -> Result<PatchReport, EditError> {
    let mut report = PatchReport::default();
    let mut working: HashMap<String, String> = HashMap::new();
    let mut changed: BTreeSet<String> = BTreeSet::new();

    for (index, patch) in spec.patches.iter().enumerate() {
        let mut matched = 0_usize;
        for file in project.overlay.effective_files() {
            let relative = file.relative.as_str();
            if !relative.ends_with(".txt") || !glob_match(&patch.target, relative) {
                continue;
            }
            matched = matched.saturating_add(1);
            let raw = match working.get(relative) {
                Some(text) => text.clone(),
                None => {
                    let bytes = std::fs::read(&file.path).map_err(|source| EditError::Io {
                        path: file.path.clone(),
                        source,
                    })?;
                    String::from_utf8_lossy(&bytes).into_owned()
                }
            };
            let parse = parse_pdx(raw.as_bytes());
            let Some(source) = SourceFile::cast(parse.syntax()) else {
                report
                    .errors
                    .push(format!("patch {index}: cannot parse `{relative}`"));
                continue;
            };
            let action_path = if patch.path.is_empty() {
                "<file>".to_owned()
            } else {
                patch.path.join("/")
            };
            match apply_one(&source, patch) {
                Ok((updated, changed_file)) => {
                    report.actions.push(PatchAction {
                        patch: index,
                        op: patch.op,
                        file: file.relative.clone(),
                        path: action_path,
                        status: if changed_file {
                            PatchStatus::Applied
                        } else {
                            PatchStatus::Unchanged
                        },
                    });
                    if changed_file {
                        working.insert(relative.to_owned(), updated);
                        changed.insert(relative.to_owned());
                    }
                }
                Err(error) => report.actions.push(PatchAction {
                    patch: index,
                    op: patch.op,
                    file: file.relative.clone(),
                    path: action_path,
                    status: PatchStatus::Failed(error.to_string()),
                }),
            }
        }
        if matched == 0 {
            report
                .errors
                .push(format!("patch {index}: no files match `{}`", patch.target));
        }
    }

    for relative in changed {
        let Some(text) = working.remove(&relative) else {
            continue;
        };
        let formatted = if options.format {
            let parse = parse_pdx(text.as_bytes());
            if !parse.errors().is_empty() {
                report.errors.push(format!(
                    "formatted result of `{relative}` has syntax errors"
                ));
                continue;
            }
            let Some(source) = SourceFile::cast(parse.syntax()) else {
                continue;
            };
            tpd_syntax::format_source(&source)
        } else {
            text
        };
        let validation = parse_pdx(formatted.as_bytes());
        if !validation.errors().is_empty() {
            report
                .errors
                .push(format!("result of `{relative}` has syntax errors"));
            continue;
        }
        if !options.dry_run {
            let out = options.out_dir.join(&relative);
            if let Some(parent) = out.parent() {
                std::fs::create_dir_all(parent).map_err(|source| EditError::Write {
                    path: parent.to_path_buf(),
                    source,
                })?;
            }
            std::fs::write(&out, &formatted).map_err(|source| EditError::Write {
                path: out.clone(),
                source,
            })?;
        }
        report.written.push(Name::new(relative));
    }
    Ok(report)
}

/// Applies one patch to a script text.
///
/// Returns the updated text and whether it changed.
///
/// # Errors
///
/// Fails when the text cannot be parsed or the target path cannot be resolved.
pub fn apply_patch_to_text(text: &str, patch: &Patch) -> Result<(String, bool), EditError> {
    let parse = parse_pdx(text.as_bytes());
    if !parse.errors().is_empty() {
        return Err(EditError::Syntax {
            path: "<source>".to_owned(),
        });
    }
    let Some(source) = SourceFile::cast(parse.syntax()) else {
        return Err(EditError::Syntax {
            path: "<source>".to_owned(),
        });
    };
    apply_one(&source, patch)
}
