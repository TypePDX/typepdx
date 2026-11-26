//! Command implementations and dispatch.
//!
//! Every subcommand lives in its own module; the dispatch table, the `Command` trait and
//! the helpers shared by several commands stay here.

mod build;
mod cache;
mod call_graph;
mod cfg;
mod check;
mod codegen;
mod cwt;
mod dataflow;
mod explain;
mod fix;
mod format;
mod index;
mod jump_table;
mod parse;
mod patch;
mod reachability;
mod rename;
mod resolve;
mod schema;
mod verify;
mod version;
mod worlds;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tpd_config::RuleShape;
use tpd_project::Project;
use tpd_session::{ResolvedSession, SessionOptions};
use tpd_span::{LineIndex, Name, SourceText, Span};

use self::version::Version;
use crate::cache::Cache;
use crate::cli::{Cli, CliCommand, FixKind};
use crate::context;
use crate::error::CliError;
use crate::render;

/// Cached generated file.
#[derive(Debug, Serialize, Deserialize)]
pub(super) struct CachedFile {
    path: String,
    contents: String,
    kind: String,
}

/// Cached compile diagnostic in source coordinates.
#[derive(Debug, Serialize, Deserialize)]
pub(super) struct CachedDiagnostic {
    line: u32,
    column: u32,
    severity: String,
    code: Option<String>,
    message: String,
}

/// Cached compile result for one `.tpd` source.
#[derive(Debug, Serialize, Deserialize)]
pub(super) struct BuildCacheEntry {
    files: Vec<CachedFile>,
    diagnostics: Vec<CachedDiagnostic>,
    module: String,
}

/// A subcommand implementation.
pub(crate) trait Command {
    /// Runs the command with explicit output sinks for testability.
    fn run(&self, out: &mut dyn Write, err: &mut dyn Write) -> Result<i32, CliError>;
}

/// Dispatches a parsed command line.
pub(crate) fn dispatch(
    cli: &Cli,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<i32, CliError> {
    match &cli.command {
        CliCommand::Version => Version.run(out, err),
        CliCommand::Parse(args) => args.run(out, err),
        CliCommand::Verify(args) => args.run(out, err),
        CliCommand::Cwt(args) => args.run(out, err),
        CliCommand::Schema(args) => args.run(out, err),
        CliCommand::Index(args) => args.run(out, err),
        CliCommand::Resolve(args) => args.run(out, err),
        CliCommand::Check(args) => args.run(out, err),
        CliCommand::Worlds(args) => args.run(out, err),
        CliCommand::JumpTable(args) => args.run(out, err),
        CliCommand::Cfg(args) => args.run(out, err),
        CliCommand::Dataflow(args) => args.run(out, err),
        CliCommand::Reachability(args) => args.run(out, err),
        CliCommand::Format(args) => args.run(out, err),
        CliCommand::Patch(args) => args.run(out, err),
        CliCommand::Codegen(args) => args.run(out, err),
        CliCommand::Build(args) => args.run(out, err),
        CliCommand::CallGraph(args) => args.run(out, err),
        CliCommand::Fix(args) => args.run(out, err),
        CliCommand::Rename(args) => args.run(out, err),
        CliCommand::Explain(args) => args.run(out, err),
        CliCommand::Cache(args) => args.run(out, err),
    }
}

/// Loads a resolved session, printing run statistics when requested.
fn load_resolved(
    args: &crate::cli::ProjectArgs,
    cache: &Cache,
    err: &mut dyn Write,
    dataflow: bool,
) -> Result<ResolvedSession, CliError> {
    let options = SessionOptions {
        include: None,
        dataflow,
    };
    let session = context::open_session(args, cache, err, options)?;
    let indexed = context::index_session(session, cache)?;
    let resolved = context::resolve_session(indexed)?;
    context::print_stats(&resolved.stats(), err);
    Ok(resolved)
}

fn parse_worlds(values: &[String]) -> Result<BTreeMap<Name, Name>, CliError> {
    let mut worlds = BTreeMap::new();
    for value in values {
        let Some((rule, option)) = value.split_once('=') else {
            return Err(CliError::usage(format!(
                "invalid `--world {value}`: expected `RULE=OPTION`"
            )));
        };
        if rule.is_empty() || option.is_empty() {
            return Err(CliError::usage(format!(
                "invalid `--world {value}`: expected `RULE=OPTION`"
            )));
        }
        worlds.insert(Name::new(rule), Name::new(option));
    }
    Ok(worlds)
}

fn tpd_sources(path: &Path) -> Result<Vec<PathBuf>, CliError> {
    let mut sources = Vec::new();
    collect_tpd(path, &mut sources)?;
    sources.sort();
    Ok(sources)
}

fn collect_tpd(path: &Path, sources: &mut Vec<PathBuf>) -> Result<(), CliError> {
    if path.is_file() {
        if path.extension().is_some_and(|extension| extension == "tpd") {
            sources.push(path.to_path_buf());
        }
        return Ok(());
    }
    let entries = std::fs::read_dir(path).map_err(|source| CliError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    for entry in entries {
        let entry = entry.map_err(|source| CliError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        collect_tpd(&entry.path(), sources)?;
    }
    Ok(())
}

fn write_syntax_errors(
    err: &mut dyn Write,
    label: &str,
    lines: &LineIndex,
    errors: &[tpd_syntax::SyntaxError],
) {
    for error in errors {
        let position = lines.line_column(error.span.start());
        let _ = writeln!(
            err,
            "{}:{}:{}: error: {}",
            label, position.line, position.column, error.kind
        );
    }
}

fn take_limit<T>(items: &[T], limit: usize) -> &[T] {
    if limit == 0 {
        items
    } else {
        &items[..limit.min(items.len())]
    }
}

/// Stable identity of one diagnostic inside a baseline report.
fn diagnostic_key(
    project: &Project,
    diagnostic: &tpd_check::Diagnostic,
) -> (String, u32, u32, String) {
    (
        diagnostic.file_span().map_or_else(String::new, |site| {
            render::file_path(project, site).to_owned()
        }),
        diagnostic.span().start(),
        diagnostic.span().end(),
        diagnostic
            .code
            .map_or("", tpd_check::Code::as_str)
            .to_owned(),
    )
}

/// True when the diagnostic belongs to a mod-provided file.
fn is_mod_file(project: &Project, diagnostic: &tpd_check::Diagnostic) -> bool {
    diagnostic
        .file()
        .and_then(|file| project.files().get(file))
        .and_then(|file| project.layer_kind(file.layer))
        .is_some_and(|kind| kind == tpd_project::LayerKind::Mod)
}

/// Reads the diagnostic identities of a previous `check --out` report.
fn baseline_keys(text: &str) -> Result<HashSet<(String, u32, u32, String)>, CliError> {
    let value: Value = serde_json::from_str(text).map_err(|source| CliError::Json {
        path: PathBuf::from("<baseline>"),
        source,
    })?;
    let mut keys = HashSet::new();
    if let Some(diagnostics) = value.get("diagnostics").and_then(Value::as_array) {
        for diagnostic in diagnostics {
            let file = diagnostic
                .get("file")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let code = diagnostic
                .get("code")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let start = diagnostic.get("start").and_then(Value::as_u64).unwrap_or(0);
            let end = diagnostic.get("end").and_then(Value::as_u64).unwrap_or(0);
            keys.insert((
                file.to_owned(),
                u32::try_from(start).unwrap_or(u32::MAX),
                u32::try_from(end).unwrap_or(u32::MAX),
                code.to_owned(),
            ));
        }
    }
    Ok(keys)
}

fn find_key<'a>(keys: impl Iterator<Item = &'a Name>, name: &str) -> Option<&'a Name> {
    keys.into_iter()
        .find(|key| key.as_str().eq_ignore_ascii_case(name))
}

fn join_names(names: &[Name]) -> String {
    if names.is_empty() {
        "none".to_owned()
    } else {
        names
            .iter()
            .map(Name::as_str)
            .collect::<Vec<_>>()
            .join(", ")
    }
}

fn first_line(text: &str) -> &str {
    text.lines().next().unwrap_or(text).trim()
}

fn cardinality_text(cardinality: &tpd_config::Cardinality) -> String {
    cardinality.max.map_or_else(
        || format!("{}..inf", cardinality.min),
        |max| format!("{}..{max}", cardinality.min),
    )
}

fn severity_text(severity: tpd_config::Severity) -> &'static str {
    match severity {
        tpd_config::Severity::Error => "error",
        tpd_config::Severity::Warning => "warning",
        tpd_config::Severity::Information => "information",
        tpd_config::Severity::Hint => "hint",
    }
}

fn rule_field_count(shape: &RuleShape) -> usize {
    match shape {
        RuleShape::Atom(_) => 0,
        RuleShape::Union(variants) => variants.iter().map(rule_field_count).sum(),
        RuleShape::Block(block) => block
            .fields
            .iter()
            .map(|field| 1_usize.saturating_add(rule_field_count(&field.rhs)))
            .sum(),
    }
}

fn shape_text(shape: &RuleShape, depth: usize) -> String {
    match shape {
        RuleShape::Atom(name) => name.as_str().to_owned(),
        RuleShape::Union(variants) => variants
            .iter()
            .map(|variant| shape_text(variant, depth))
            .collect::<Vec<_>>()
            .join(" | "),
        RuleShape::Block(block) => {
            if depth >= 2 {
                return "{…}".to_owned();
            }
            let mut parts: Vec<String> = block
                .fields
                .iter()
                .take(8)
                .map(|field| format!("{}: {}", field.key, shape_text(&field.rhs, depth + 1)))
                .collect();
            if block.fields.len() > 8 {
                parts.push("…".to_owned());
            }
            if !block.items.is_empty() {
                parts.push("…items".to_owned());
            }
            format!("{{ {} }}", parts.join(", "))
        }
    }
}

#[derive(Debug, Clone)]
struct PlannedFix {
    kind: FixKind,
    file: Name,
    span: Span,
    replacement: String,
    description: String,
}

impl PlannedFix {
    fn kind_label(&self) -> &'static str {
        match self.kind {
            FixKind::Case => "case",
            FixKind::Loc => "loc",
            FixKind::Suppress => "suppress",
        }
    }
}

fn fix_source<'a>(
    project: &Project,
    file: tpd_span::FileId,
    cache: &'a mut HashMap<tpd_span::FileId, (String, LineIndex)>,
) -> Option<&'a (String, LineIndex)> {
    if let std::collections::hash_map::Entry::Vacant(slot) = cache.entry(file) {
        let bytes = project
            .files()
            .get(file)
            .and_then(|entry| std::fs::read(&entry.path).ok())?;
        let text = SourceText::decode(&bytes).text().to_owned();
        let lines = LineIndex::new(&text);
        slot.insert((text, lines));
    }
    cache.get(&file)
}
