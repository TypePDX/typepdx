//! `fix` command.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Write;
use std::path::PathBuf;

use serde_json::{Value, json};
use tpd_check::{CheckOptions, Code, check};
use tpd_span::{LineIndex, Name, SourceText, Span};

use super::{Command, PlannedFix, fix_source, load_resolved};
use crate::cache::Cache;
use crate::cli::{FixArgs, FixKind};
use crate::context;
use crate::error::CliError;
use crate::render;

impl Command for FixArgs {
    fn run(&self, out: &mut dyn Write, err: &mut dyn Write) -> Result<i32, CliError> {
        let cache = Cache::discover(self.project.no_cache);
        let session = load_resolved(&self.project, &cache, err, false)?;
        let project = session.project();
        let report = check(
            project,
            session.schema(),
            session.index(),
            session.resolution(),
            &CheckOptions::default(),
            Some(session.world()),
        );
        let wanted = |kind: FixKind| self.only.is_empty() || self.only.contains(&kind);
        let mut fixes: Vec<PlannedFix> = Vec::new();
        if wanted(FixKind::Case) {
            for diagnostic in &report.diagnostics {
                let Some(suggestion) = diagnostic
                    .data()
                    .suggestion
                    .as_ref()
                    .filter(|suggestion| suggestion.case_differs)
                else {
                    continue;
                };
                let (Some(entry), Some(site)) = (
                    diagnostic.file().and_then(|file| project.files().get(file)),
                    diagnostic.file_span(),
                ) else {
                    continue;
                };
                fixes.push(PlannedFix {
                    kind: FixKind::Case,
                    file: entry.relative.clone(),
                    span: site.span,
                    replacement: suggestion.replacement.as_str().to_owned(),
                    description: format!(
                        "correct case to `{}` ({})",
                        suggestion.replacement,
                        code_label(diagnostic)
                    ),
                });
            }
        }
        let mut loc_keys: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
        if wanted(FixKind::Loc) {
            for diagnostic in report.of_code(Code::UndefinedLocalisation) {
                if let Some(missing) = &diagnostic.data().missing_localisation {
                    loc_keys.insert(missing.key.as_str().to_owned());
                }
            }
        }
        if wanted(FixKind::Suppress) {
            let mut sources: HashMap<tpd_span::FileId, (String, LineIndex)> = HashMap::new();
            let mut inserted: HashSet<(tpd_span::FileId, u32)> = HashSet::new();
            for diagnostic in &report.diagnostics {
                let Some(file) = diagnostic.file() else {
                    continue;
                };
                let Some((_text, lines)) = fix_source(project, file, &mut sources) else {
                    continue;
                };
                let Some(entry) = project.files().get(file) else {
                    continue;
                };
                let position = lines.line_column(diagnostic.span().start());
                let Some(line_start) = lines.line_start(position.line) else {
                    continue;
                };
                if !inserted.insert((file, line_start)) {
                    continue;
                }
                let code = code_label(diagnostic);
                fixes.push(PlannedFix {
                    kind: FixKind::Suppress,
                    file: entry.relative.clone(),
                    span: Span::empty(line_start),
                    replacement: format!("# typepdx: allow-next({code})\n"),
                    description: format!("suppress {code} at line {}", position.line),
                });
            }
        }

        fixes.sort_by(|left, right| {
            left.file
                .as_str()
                .cmp(right.file.as_str())
                .then_with(|| left.span.start().cmp(&right.span.start()))
                .then_with(|| left.kind.cmp(&right.kind))
        });
        let limit = if self.limit == 0 {
            usize::MAX
        } else {
            self.limit
        };
        for fix in fixes.iter().take(limit) {
            render::line(
                out,
                format!(
                    "{} {}:{}: {}",
                    fix.kind_label(),
                    fix.file,
                    fix.span.start(),
                    fix.description
                ),
            );
        }
        if !loc_keys.is_empty() {
            render::line(
                out,
                format!(
                    "loc: generate {} missing English key(s): {}",
                    loc_keys.len(),
                    loc_keys.iter().cloned().collect::<Vec<_>>().join(", ")
                ),
            );
        }
        let generated_loc = (FixKind::Loc, loc_keys);
        let mut written: Vec<String> = Vec::new();
        if self.write {
            let out_dir = self
                .out
                .clone()
                .unwrap_or_else(|| PathBuf::from("target/fixed"));
            let mut by_file: BTreeMap<Name, Vec<&PlannedFix>> = BTreeMap::new();
            for fix in &fixes {
                by_file.entry(fix.file.clone()).or_default().push(fix);
            }
            for (file, edits) in &by_file {
                let bytes = context::read_bytes_from_project(project, file)?;
                let text = SourceText::decode(&bytes).text().to_owned();
                let mut updated = text;
                let mut sorted: Vec<&PlannedFix> = edits.clone();
                sorted.sort_by_key(|fix| std::cmp::Reverse(fix.span.start()));
                for fix in sorted {
                    let start = usize::try_from(fix.span.start())
                        .unwrap_or(0)
                        .min(updated.len());
                    let end = usize::try_from(fix.span.end())
                        .unwrap_or(start)
                        .min(updated.len());
                    if start <= end {
                        updated.replace_range(start..end, &fix.replacement);
                    }
                }
                let target = out_dir.join(file.as_str());
                context::write_text(&target, &updated)?;
                written.push(file.as_str().to_owned());
            }
            if !generated_loc.1.is_empty() {
                let mut content = String::from("l_english:\n");
                for key in &generated_loc.1 {
                    content.push_str(&format!(" {key}:0 \"{key}\"\n"));
                }
                let target = out_dir.join("localisation/english/typepdx_fixes_l_english.yml");
                context::write_text(&target, &content)?;
                written.push("localisation/english/typepdx_fixes_l_english.yml".to_owned());
            }
        }
        if let Some(path) = &self.json_out {
            let fixes: Vec<Value> = fixes
                .iter()
                .map(|fix| {
                    json!({
                        "kind": fix.kind_label(),
                        "file": fix.file,
                        "start": fix.span.start(),
                        "end": fix.span.end(),
                        "replacement": fix.replacement,
                        "description": fix.description,
                    })
                })
                .collect();
            let value = json!({
                "fixes": fixes,
                "loc_keys": generated_loc.1.iter().collect::<Vec<_>>(),
                "written": written,
                "apply": self.write,
            });
            context::write_json(path, &value)?;
        }
        Ok(0)
    }
}

/// Code label a report prints for a diagnostic.
fn code_label(diagnostic: &tpd_check::Diagnostic) -> &'static str {
    diagnostic.code.map_or("", tpd_check::Code::as_str)
}
