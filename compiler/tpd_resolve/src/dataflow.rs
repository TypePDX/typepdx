//! Variable and event-target dataflow.
//!
//! The analysis records writes and reads of script variables (`set_variable`,
//! `add_to_variable`, `var:`/`temp_var:` atoms, ...) and event targets
//! (`save_event_target_as`, `event_target:` atoms). Temp variables and event targets that
//! are read but never written anywhere in the project are reported as warnings.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde_json::{Value, json};
use tpd_config::Schema;
use tpd_hir::{
    Context as HirContext, HirArena, HirFile, HirId, HirNode, HirStatement, HirValue, Lowerer,
};
use tpd_index::ContentDb;
use tpd_project::{FileReader, Project, RealFiles};
use tpd_span::{FileId, FileSpan, Name, Span};
use tpd_syntax::{AstNode, Parse, SourceFile};

use crate::ResolveError;
use crate::util::with_parse;

/// Variable operation kind.
#[derive(Debug, Clone, Copy, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VarOp {
    /// Assignment.
    Write,
    /// Read-modify-write.
    Modify,
    /// Plain read.
    Read,
}

impl VarOp {
    /// Stable label used in reports.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Write => "write",
            Self::Modify => "modify",
            Self::Read => "read",
        }
    }
}

/// One variable or event-target use.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct VarUse {
    /// Variable or event-target name.
    pub name: Name,
    /// Operation.
    pub op: VarOp,
    /// Temporary variable (`temp_var:` or `*_temp_*` naming).
    pub temp: bool,
    /// File and byte range of the use.
    pub site: FileSpan,
    /// Scripted effect/trigger containing the use, when known.
    pub script: Option<Name>,
}

/// Reads and writes of one name.
#[derive(Debug, Clone, Default, Eq, PartialEq)]
pub struct DataflowFacts {
    /// Writes (including modify reads).
    pub writes: Vec<VarUse>,
    /// Reads.
    pub reads: Vec<VarUse>,
}

/// Dataflow diagnostic codes.
#[derive(Debug, Clone, Copy, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum DataflowCode {
    /// Temp variable read but never written (`TPD4001`).
    #[serde(rename = "TPD4001")]
    TempVariableReadBeforeWrite,
    /// Event target read but never saved (`TPD4002`).
    #[serde(rename = "TPD4002")]
    EventTargetReadBeforeSave,
}

impl DataflowCode {
    /// Stable label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::TempVariableReadBeforeWrite => "TPD4001",
            Self::EventTargetReadBeforeSave => "TPD4002",
        }
    }
}

/// One dataflow issue.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct DataflowIssue {
    /// Stable code.
    pub code: DataflowCode,
    /// Message.
    pub message: String,
    /// File and byte range of the first read.
    pub site: FileSpan,
}

/// Result of a dataflow run.
#[derive(Debug, Clone, Default, Eq, PartialEq)]
pub struct DataflowReport {
    /// Variables by name.
    pub variables: BTreeMap<Name, DataflowFacts>,
    /// Event targets by name.
    pub event_targets: BTreeMap<Name, DataflowFacts>,
    /// Issues.
    pub issues: Vec<DataflowIssue>,
    /// Files scanned.
    pub files: usize,
}

impl DataflowReport {
    /// Total variable writes.
    #[must_use]
    pub fn write_count(&self) -> usize {
        self.variables
            .values()
            .map(|facts| facts.writes.len())
            .sum()
    }

    /// Total variable reads.
    #[must_use]
    pub fn read_count(&self) -> usize {
        self.variables.values().map(|facts| facts.reads.len()).sum()
    }

    /// Serialises the report, resolving file handles through `project`.
    ///
    /// # Errors
    ///
    /// Returns the serialisation error.
    pub fn to_json_pretty(&self, project: &Project) -> serde_json::Result<String> {
        serde_json::to_string_pretty(&self.to_value(project))
    }

    /// Builds the documented JSON shape, with paths at the boundary.
    #[must_use]
    pub fn to_value(&self, project: &Project) -> Value {
        let variables: BTreeMap<&str, Value> = self
            .variables
            .iter()
            .map(|(name, facts)| (name.as_str(), facts_value(project, facts)))
            .collect();
        let event_targets: BTreeMap<&str, Value> = self
            .event_targets
            .iter()
            .map(|(name, facts)| (name.as_str(), facts_value(project, facts)))
            .collect();
        let issues: Vec<Value> = self
            .issues
            .iter()
            .map(|issue| {
                json!({
                    "code": issue.code.as_str(),
                    "message": issue.message,
                    "path": path_of(project, issue.site),
                    "span": span_value(issue.site),
                })
            })
            .collect();
        json!({
            "variables": variables,
            "event_targets": event_targets,
            "issues": issues,
            "files": self.files,
        })
    }
}

fn facts_value(project: &Project, facts: &DataflowFacts) -> Value {
    json!({
        "writes": facts.writes.iter().map(|usage| use_value(project, usage)).collect::<Vec<_>>(),
        "reads": facts.reads.iter().map(|usage| use_value(project, usage)).collect::<Vec<_>>(),
    })
}

fn use_value(project: &Project, usage: &VarUse) -> Value {
    json!({
        "name": usage.name,
        "op": usage.op.as_str(),
        "temp": usage.temp,
        "path": path_of(project, usage.site),
        "span": span_value(usage.site),
        "script": usage.script,
    })
}

fn path_of(project: &Project, site: FileSpan) -> &str {
    project
        .files()
        .get(site.file)
        .map_or("", |file| file.relative.as_str())
}

fn span_value(site: FileSpan) -> Value {
    json!([site.span.start(), site.span.end()])
}

/// Analyzes variable and event-target dataflow for a project.
///
/// # Errors
///
/// Fails when a project file cannot be read.
pub fn analyze_dataflow(
    project: &Project,
    schema: &Schema,
    index: &ContentDb,
) -> Result<DataflowReport, ResolveError> {
    analyze_dataflow_with(project, schema, index, None, &RealFiles)
}

/// Analyzes dataflow reusing syntax trees parsed by an earlier stage.
///
/// # Errors
///
/// Fails when a file has no cached tree and cannot be read.
pub fn analyze_dataflow_cached(
    project: &Project,
    schema: &Schema,
    index: &ContentDb,
    parses: &HashMap<FileId, Parse>,
    reader: &dyn FileReader,
) -> Result<DataflowReport, ResolveError> {
    analyze_dataflow_with(project, schema, index, Some(parses), reader)
}

fn analyze_dataflow_with(
    project: &Project,
    schema: &Schema,
    index: &ContentDb,
    parses: Option<&HashMap<FileId, Parse>>,
    reader: &dyn FileReader,
) -> Result<DataflowReport, ResolveError> {
    let scripted_effects = symbol_set(index, "scripted_effect");
    let scripted_triggers = symbol_set(index, "scripted_trigger");
    let lowerer = Lowerer::new(schema, &scripted_effects, &scripted_triggers);
    let starts_by_file = starts_by_file(index);
    let empty = HashSet::new();

    let mut report = DataflowReport::default();
    for file in project.files().files() {
        let relative = &file.relative;
        if !relative.as_str().ends_with(".txt") {
            continue;
        }
        with_parse(file, reader, parses, |parse| {
            let Some(source) = SourceFile::cast(parse.syntax()) else {
                return;
            };
            let data_starts = starts_by_file.get(&file.id).unwrap_or(&empty);
            let hir =
                lowerer.lower_source(&source, root_context_for(relative.as_str()), data_starts);
            report.files = report.files.saturating_add(1);
            let mut walker = Walker {
                file: file.id,
                relative,
                report: &mut report,
                hir: &hir,
            };
            for &root in hir.roots() {
                walker.walk_item(root, None);
            }
        })?;
    }
    report.issues = collect_issues(&report);
    Ok(report)
}

fn root_context_for(relative: &str) -> HirContext {
    if relative.contains("common/scripted_effects/") {
        HirContext::Effect
    } else if relative.contains("common/scripted_triggers/") {
        HirContext::Trigger
    } else {
        HirContext::Data
    }
}

fn symbol_set(index: &ContentDb, type_name: &str) -> HashSet<Name> {
    index
        .symbols_of(type_name)
        .map_or_else(HashSet::new, |definitions| {
            definitions.keys().cloned().collect()
        })
}

fn starts_by_file(index: &ContentDb) -> HashMap<FileId, HashSet<u32>> {
    let mut starts: HashMap<FileId, HashSet<u32>> = HashMap::new();
    for definitions in index.symbols.values() {
        for locations in definitions.values() {
            for location in locations {
                starts
                    .entry(location.site.file)
                    .or_default()
                    .insert(location.site.span.start());
            }
        }
    }
    starts
}

struct Walker<'a> {
    file: FileId,
    relative: &'a Name,
    report: &'a mut DataflowReport,
    hir: &'a HirFile,
}

impl Walker<'_> {
    fn walk_item(&mut self, id: HirId, script: Option<&Name>) {
        match self.hir.arena().node(id) {
            Some(HirNode::Statement(statement)) => self.walk_statement(statement, script),
            Some(HirNode::Block(block)) => {
                for &item in &block.items {
                    self.walk_item(item, script);
                }
            }
            Some(HirNode::Atom(atom)) => {
                self.record_atom_reads(atom.name(), script, Span::empty(0));
            }
            None => {}
        }
    }

    fn walk_statement(&mut self, statement: &HirStatement, script: Option<&Name>) {
        let key = statement
            .schema_key
            .as_deref()
            .unwrap_or(statement.key.as_str());
        let span = statement.span;
        let next_script = if script.is_none()
            && statement.context == HirContext::Data
            && self.relative.as_str().contains("scripted_")
            && matches!(statement.value, HirValue::Block(_))
        {
            Some(statement.key.clone())
        } else {
            script.cloned()
        };
        let script = next_script.as_ref().or(script);

        match key {
            "set_variable" | "set_temp_variable" | "set_variable_to_random" => {
                if let Some(name) = variable_name(self.hir.arena(), statement) {
                    self.record(&name, VarOp::Write, span, script);
                }
            }
            "add_to_variable"
            | "subtract_from_variable"
            | "multiply_variable"
            | "divide_variable"
            | "clamp_variable"
            | "round_variable"
            | "add_to_temp_variable"
            | "subtract_from_temp_variable" => {
                if let Some(name) = variable_name(self.hir.arena(), statement) {
                    self.record(&name, VarOp::Modify, span, script);
                }
            }
            "check_variable" | "has_variable" | "check_variable_tooltip" => {
                if let Some(name) = variable_name(self.hir.arena(), statement) {
                    self.record(&name, VarOp::Read, span, script);
                }
            }
            "save_event_target_as" | "save_global_event_target_as" => {
                if let Some(value) = hir_value_atom(statement) {
                    self.record_event_target(value, VarOp::Write, span, script);
                }
            }
            _ => {}
        }

        if let Some(block) = statement.block_id() {
            for &item in self.hir.arena().items(block) {
                self.walk_item(item, script);
            }
        } else if let Some(value) = hir_value_atom(statement) {
            self.record_atom_reads(value, script, span);
        }
    }

    fn record_atom_reads(&mut self, atom: &Name, script: Option<&Name>, span: Span) {
        for token in atom.as_str().split_whitespace() {
            if let Some(name) = token
                .strip_prefix("var:")
                .or_else(|| token.strip_prefix("temp_var:"))
            {
                let temp = token.starts_with("temp_var:");
                let name = tpd_hir::clean_atom(name);
                self.record_with(&name, VarOp::Read, temp, span, script);
            }
            if let Some(name) = token.strip_prefix("event_target:") {
                let name = tpd_hir::clean_atom(name);
                self.record_event_target(&name, VarOp::Read, span, script);
            }
        }
    }

    fn record(&mut self, name: &Name, op: VarOp, span: Span, script: Option<&Name>) {
        let temp = is_temp_name(name.as_str());
        self.record_with(name, op, temp, span, script);
    }

    fn record_with(
        &mut self,
        name: &Name,
        op: VarOp,
        temp: bool,
        span: Span,
        script: Option<&Name>,
    ) {
        let usage = VarUse {
            name: name.clone(),
            op,
            temp,
            site: FileSpan::new(self.file, span),
            script: script.cloned(),
        };
        let facts = self.report.variables.entry(name.clone()).or_default();
        match op {
            VarOp::Write | VarOp::Modify => facts.writes.push(usage),
            VarOp::Read => facts.reads.push(usage),
        }
    }

    fn record_event_target(&mut self, name: &Name, op: VarOp, span: Span, script: Option<&Name>) {
        let usage = VarUse {
            name: name.clone(),
            op,
            temp: false,
            site: FileSpan::new(self.file, span),
            script: script.cloned(),
        };
        let facts = self.report.event_targets.entry(name.clone()).or_default();
        match op {
            VarOp::Write | VarOp::Modify => facts.writes.push(usage),
            VarOp::Read => facts.reads.push(usage),
        }
    }
}

fn hir_value_atom(statement: &HirStatement) -> Option<&Name> {
    match &statement.value {
        HirValue::Atom(atom) => (!atom.is_empty()).then_some(atom.name()),
        HirValue::Block(_) | HirValue::None => None,
    }
}

fn variable_name(arena: &HirArena, statement: &HirStatement) -> Option<Name> {
    if let Some(block) = statement.block_id() {
        if let Some(atom) = arena.field_atom(block, "var")
            && !atom.is_empty()
        {
            return Some(atom.name().clone());
        }
        for (_, child) in arena.statements(block) {
            if matches!(
                child.key.as_str(),
                "value" | "compare" | "tooltip" | "target" | "days" | "months" | "years"
            ) {
                continue;
            }
            if let HirValue::Atom(atom) = &child.value
                && !atom.is_empty()
            {
                return Some(atom.name().clone());
            }
        }
        None
    } else {
        statement
            .value
            .atom()
            .map(|atom| atom.name().clone())
            .filter(|name| !name.is_empty())
    }
}

fn collect_issues(report: &DataflowReport) -> Vec<DataflowIssue> {
    let mut issues = Vec::new();
    for (name, facts) in &report.variables {
        if facts.reads.is_empty() || !facts.writes.is_empty() {
            continue;
        }
        let Some(first) = facts.reads.first() else {
            continue;
        };
        if facts.reads.iter().all(|usage| usage.temp) || is_temp_name(name.as_str()) {
            issues.push(DataflowIssue {
                code: DataflowCode::TempVariableReadBeforeWrite,
                message: format!("temp variable `{name}` is read but never written"),
                site: first.site,
            });
        }
    }
    for (name, facts) in &report.event_targets {
        if facts.reads.is_empty() || !facts.writes.is_empty() {
            continue;
        }
        let Some(first) = facts.reads.first() else {
            continue;
        };
        issues.push(DataflowIssue {
            code: DataflowCode::EventTargetReadBeforeSave,
            message: format!("event target `{name}` is read but never saved"),
            site: first.site,
        });
    }
    issues.sort_by(|left, right| {
        left.site
            .cmp(&right.site)
            .then_with(|| left.code.as_str().cmp(right.code.as_str()))
    });
    issues
}

fn is_temp_name(name: &str) -> bool {
    name.starts_with("temp_var:")
        || name.contains("_temp_")
        || name.starts_with("temp_")
        || name.contains("::temp")
}
