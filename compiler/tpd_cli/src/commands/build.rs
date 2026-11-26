//! `build` command.

use std::collections::BTreeSet;
use std::io::Write;
use std::path::PathBuf;

use tpd_lang::{CompileOptions, compile, parse_tpd};
use tpd_span::{LineIndex, Name};

use super::{BuildCacheEntry, CachedDiagnostic, CachedFile, Command, parse_worlds, tpd_sources};
use crate::cache::{self, Cache};
use crate::cli::BuildArgs;
use crate::context;
use crate::error::CliError;
use crate::render;

impl Command for BuildArgs {
    fn run(&self, out: &mut dyn Write, err: &mut dyn Write) -> Result<i32, CliError> {
        self.project.require_schema_source()?;
        let sources = tpd_sources(&self.src)?;
        if sources.is_empty() {
            return Err(CliError::usage(format!(
                "no `.tpd` files found under `{}`",
                self.src.display()
            )));
        }
        let cache = Cache::discover(self.project.no_cache);
        let project = context::load_project(&self.project, err)?;
        let schema = context::load_schema(&self.project, &cache)?;
        let index = context::build_index(&project, &schema, &cache)?;
        let out_dir = self
            .out
            .clone()
            .unwrap_or_else(|| PathBuf::from("target/tpd-build"));
        let worlds = parse_worlds(&self.world)?;
        let world_pairs: Vec<(String, String)> = worlds
            .iter()
            .map(|(rule, option)| (rule.as_str().to_owned(), option.as_str().to_owned()))
            .collect();
        let dlcs: Vec<String> = self.dlc.clone();
        let options = CompileOptions {
            worlds,
            dlcs: dlcs.iter().map(Name::new).collect(),
        };

        let mut errors = 0_usize;
        let mut modules: BTreeSet<Name> = BTreeSet::new();
        let mut written = 0_usize;
        let mut mismatched = 0_usize;
        for source_path in &sources {
            let text = context::read_text(source_path)?;
            let label = source_path.display().to_string();
            let key = cache::build_key(&schema, &project, &text, &world_pairs, &dlcs);
            let entry = match cache.load::<BuildCacheEntry>("build", &key) {
                Some(entry) => entry,
                None => {
                    let parsed = match parse_tpd(&text) {
                        Ok(parsed) => parsed,
                        Err(error) => {
                            let lines = LineIndex::new(&text);
                            let position = lines.line_column(error.span.start());
                            let _ = writeln!(
                                err,
                                "{label}:{}:{}: error: {}",
                                position.line, position.column, error.message
                            );
                            return Ok(2);
                        }
                    };
                    let output = compile(&project, &schema, &index, &parsed, &label, &options)?;
                    let lines = LineIndex::new(&text);
                    let diagnostics = output
                        .diagnostics
                        .iter()
                        .map(|diagnostic| {
                            let position = lines.line_column(diagnostic.span().start());
                            CachedDiagnostic {
                                line: position.line,
                                column: position.column,
                                severity: diagnostic.severity.label().to_owned(),
                                code: diagnostic.code.map(|code| code.as_str().to_owned()),
                                message: diagnostic.message.clone(),
                            }
                        })
                        .collect();
                    let files = output
                        .files
                        .iter()
                        .map(|file| CachedFile {
                            path: file.path.to_string_lossy().replace('\\', "/"),
                            contents: file.contents.clone(),
                            kind: file.kind.to_string(),
                        })
                        .collect();
                    let entry = BuildCacheEntry {
                        files,
                        diagnostics,
                        module: output.module.to_string(),
                    };
                    cache.store("build", &key, &entry);
                    entry
                }
            };
            for diagnostic in &entry.diagnostics {
                let code = diagnostic
                    .code
                    .as_ref()
                    .map_or_else(String::new, |code| format!("[{code}]"));
                let _ = writeln!(
                    err,
                    "{label}:{}:{}: {}{code}: {}",
                    diagnostic.line, diagnostic.column, diagnostic.severity, diagnostic.message
                );
                if diagnostic.severity == "error" {
                    errors = errors.saturating_add(1);
                }
            }
            modules.insert(Name::new(entry.module.as_str()));
            for file in &entry.files {
                let target = out_dir.join(&file.path);
                if self.check {
                    let existing = std::fs::read_to_string(&target).ok();
                    if existing.as_deref() != Some(file.contents.as_str()) {
                        mismatched = mismatched.saturating_add(1);
                        render::line(out, format!("would regenerate {}", file.path));
                    }
                    continue;
                }
                context::write_text(&target, &file.contents)?;
                written = written.saturating_add(1);
                render::line(out, format!("wrote {} ({})", file.path, file.kind));
            }
        }
        for module in modules {
            render::line(out, format!("module {module}"));
        }
        if self.check {
            render::line(
                out,
                format!("{mismatched} file(s) differ from generated content"),
            );
            return Ok(if errors > 0 || mismatched > 0 { 1 } else { 0 });
        }
        render::line(out, format!("{written} file(s) written, {errors} error(s)"));
        Ok(if errors > 0 { 1 } else { 0 })
    }
}
