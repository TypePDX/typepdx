use std::collections::HashMap;
use std::path::PathBuf;

use tpd_project::Project;
use tpd_span::Name;
use tpd_syntax::{AstNode, SourceFile, Value, parse_pdx};

use crate::codegen::{CodegenSpec, GeneratedFile, Generator};
use crate::error::EditError;
use crate::ir::{PdxBlock, PdxValue};
use crate::patch::{Patch, PatchOp, apply_patch_to_text};

use super::{StateDeltas, snippet_value};

impl Generator for StateDeltas {
    fn name(&self) -> &'static str {
        "state"
    }

    fn generate(
        &self,
        spec: &CodegenSpec,
        project: &Project,
    ) -> Result<Vec<GeneratedFile>, EditError> {
        generate_state_deltas(spec, project)
    }
}

fn generate_state_deltas(
    spec: &CodegenSpec,
    project: &Project,
) -> Result<Vec<GeneratedFile>, EditError> {
    if spec.state_deltas.is_empty() {
        return Ok(Vec::new());
    }
    let files = index_state_files(project)?;
    let mut outputs = Vec::new();
    for delta in &spec.state_deltas {
        let Some((relative, path)) = files.get(&delta.state) else {
            return Err(EditError::StateNotFound { state: delta.state });
        };
        let bytes = std::fs::read(path).map_err(|source| EditError::Io {
            path: path.clone(),
            source,
        })?;
        let mut text = tpd_span::SourceText::decode(&bytes).text().to_owned();

        let has_history = has_key(&text, &["state", "history"]);
        let mut history = PdxBlock::new();
        if let Some(owner) = &delta.owner {
            history.atom("owner", owner);
        }
        for extra in &delta.history {
            history.set(
                &extra.key,
                snippet_value(extra.value.as_deref().unwrap_or("yes"))?,
            );
        }

        if has_history {
            if let Some(owner) = &delta.owner
                && has_key(&text, &["state", "history", "owner"])
            {
                let patch = replace_patch(relative, &["state", "history", "owner"], owner);
                text = apply_patch(&text, &patch)?;
            }
            if !history.is_empty() {
                let patch = merge_patch(relative, &["state", "history"], &history.render_value());
                text = apply_patch(&text, &patch)?;
            }
            for (building, level) in &delta.buildings {
                if has_key(&text, &["state", "history", "buildings", building]) {
                    let patch = replace_patch(
                        relative,
                        &["state", "history", "buildings", building],
                        &level.to_string(),
                    );
                    text = apply_patch(&text, &patch)?;
                } else if has_key(&text, &["state", "history", "buildings"]) {
                    let patch = merge_patch(
                        relative,
                        &["state", "history", "buildings"],
                        &format!("{building} = {level}\n"),
                    );
                    text = apply_patch(&text, &patch)?;
                } else {
                    let mut wrapper = PdxBlock::new();
                    let mut buildings = PdxBlock::new();
                    buildings.atom(building, level.to_string());
                    wrapper.set_block("buildings", buildings);
                    let patch =
                        merge_patch(relative, &["state", "history"], &wrapper.render_value());
                    text = apply_patch(&text, &patch)?;
                }
            }
            for tag in &delta.add_core_of {
                let patch = extend_patch(
                    relative,
                    &["state", "history"],
                    &format!("add_core_of = {tag}\n"),
                );
                text = apply_patch(&text, &patch)?;
            }
            for tag in &delta.remove_core_of {
                let patch = extend_patch(
                    relative,
                    &["state", "history"],
                    &format!("remove_core_of = {tag}\n"),
                );
                text = apply_patch(&text, &patch)?;
            }
        } else {
            let mut history = history;
            if !delta.buildings.is_empty() {
                let mut buildings = PdxBlock::new();
                for (building, level) in &delta.buildings {
                    buildings.atom(building, level.to_string());
                }
                history.set_block("buildings", buildings);
            }
            for tag in &delta.add_core_of {
                history.set("add_core_of", PdxValue::atom(tag));
            }
            for tag in &delta.remove_core_of {
                history.set("remove_core_of", PdxValue::atom(tag));
            }
            if !history.is_empty() {
                let mut wrapper = PdxBlock::new();
                wrapper.set_block("history", history);
                let patch = merge_patch(relative, &["state"], &wrapper.render_value());
                text = apply_patch(&text, &patch)?;
            }
        }

        if !delta.state_fields.is_empty() {
            let mut fields = PdxBlock::new();
            for field in &delta.state_fields {
                fields.set(
                    &field.key,
                    snippet_value(field.value.as_deref().unwrap_or("yes"))?,
                );
            }
            let patch = merge_patch(relative, &["state"], &fields.render_value());
            text = apply_patch(&text, &patch)?;
        }

        let parse = parse_pdx(text.as_bytes());
        if !parse.errors().is_empty() {
            return Err(EditError::GeneratedInvalid {
                path: relative.as_str().to_owned(),
            });
        }
        let Some(source) = SourceFile::cast(parse.syntax()) else {
            return Err(EditError::GeneratedInvalid {
                path: relative.as_str().to_owned(),
            });
        };
        let formatted = tpd_syntax::format_source(&source);
        outputs.push(GeneratedFile::new(
            "state_delta",
            relative.as_str().to_owned(),
            formatted,
        ));
    }
    Ok(outputs)
}

fn index_state_files(project: &Project) -> Result<HashMap<u32, (Name, PathBuf)>, EditError> {
    let mut files = HashMap::new();
    for file in project.overlay.effective_files() {
        let relative = &file.relative;
        if !relative.as_str().starts_with("history/states/") || !relative.as_str().ends_with(".txt")
        {
            continue;
        }
        let bytes = std::fs::read(&file.path).map_err(|source| EditError::Io {
            path: file.path.clone(),
            source,
        })?;
        let parse = parse_pdx(&bytes);
        let Some(source) = SourceFile::cast(parse.syntax()) else {
            continue;
        };
        for statement in source.statements() {
            if !statement.key_is("state") {
                continue;
            }
            let Some(block) = statement.block() else {
                continue;
            };
            let id = block
                .statements()
                .find(|child| child.key_is("id"))
                .and_then(|child| child.value())
                .and_then(|value| clean_value(&value).parse::<u32>().ok());
            if let Some(id) = id {
                files
                    .entry(id)
                    .or_insert_with(|| (relative.clone(), file.path.clone()));
            }
        }
    }
    Ok(files)
}

fn merge_patch(relative: &Name, path: &[&str], value: &str) -> Patch {
    build_patch(relative, path, PatchOp::Merge, value)
}

fn replace_patch(relative: &Name, path: &[&str], value: &str) -> Patch {
    build_patch(relative, path, PatchOp::Replace, value)
}

fn extend_patch(relative: &Name, path: &[&str], value: &str) -> Patch {
    build_patch(relative, path, PatchOp::Extend, value)
}

fn build_patch(relative: &Name, path: &[&str], op: PatchOp, value: &str) -> Patch {
    Patch {
        target: relative.as_str().to_owned(),
        path: path.iter().map(|segment| (*segment).to_owned()).collect(),
        id: None,
        op,
        value: Some(value.to_owned()),
        description: None,
    }
}

fn apply_patch(text: &str, patch: &Patch) -> Result<String, EditError> {
    let (updated, _) = apply_patch_to_text(text, patch)?;
    Ok(updated)
}

fn has_key(text: &str, path: &[&str]) -> bool {
    let parse = parse_pdx(text.as_bytes());
    let Some(source) = SourceFile::cast(parse.syntax()) else {
        return false;
    };
    let mut candidates: Vec<tpd_syntax::Statement> = source.statements().collect();
    let mut first = true;
    for segment in path {
        if first {
            candidates.retain(|candidate| {
                candidate
                    .key_token()
                    .is_some_and(|token| token.text() == *segment)
            });
            first = false;
        } else {
            let mut next = Vec::new();
            for candidate in &candidates {
                if let Some(block) = candidate.block() {
                    for child in block.statements() {
                        if child
                            .key_token()
                            .is_some_and(|token| token.text() == *segment)
                        {
                            next.push(child);
                        }
                    }
                }
            }
            candidates = next;
        }
        if candidates.is_empty() {
            return false;
        }
    }
    !candidates.is_empty()
}

fn clean_value(value: &Value) -> String {
    let text = value.text();
    let trimmed = text.trim();
    trimmed
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or(trimmed)
        .trim()
        .to_owned()
}
