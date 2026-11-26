//! Scripted effect/trigger call graph and transitive dead-code detection.
//!
//! Nodes are scripted definitions from the content index. Edges are calls discovered while
//! walking the lowered HIR: a statement whose key matches a scripted definition is an edge,
//! and keys containing `$` are recorded as dynamic calls (their target cannot be resolved
//! statically). Calls made outside scripted definitions (events, on_actions, focus rewards,
//! decisions, history, ...) are entry roots. A definition is dead when no path from a root
//! reaches it; when dynamic calls exist the report says how many, because they may reach
//! anything.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

use serde_json::{Value, json};
use tpd_config::Schema;
use tpd_hir::{Context, HirFile, HirId, HirNode, HirStatement, Lowerer};
use tpd_index::ContentDb;
use tpd_project::{FileReader, Project, RealFiles};
use tpd_span::{FileId, FileSpan, Name};
use tpd_syntax::{AstNode, Parse, SourceFile};

use crate::ResolveError;
use crate::util::with_parse;

/// Kind of a scripted callable.
#[derive(Debug, Clone, Copy, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CallableKind {
    /// `common/scripted_effects/`.
    ScriptedEffect,
    /// `common/scripted_triggers/`.
    ScriptedTrigger,
}

impl CallableKind {
    /// Stable label used in reports.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ScriptedEffect => "scripted_effect",
            Self::ScriptedTrigger => "scripted_trigger",
        }
    }
}

/// One scripted definition.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct CallGraphNode {
    /// Definition name.
    pub name: Name,
    /// Callable kind.
    pub kind: CallableKind,
    /// File and byte range of the definition.
    pub site: FileSpan,
}

/// One call edge; `caller` is `None` for entry roots.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct CallGraphEdge {
    /// Calling scripted definition, if any.
    pub caller: Option<Name>,
    /// Called name (may contain `$` when dynamic).
    pub callee: Name,
    /// File and byte range of the call.
    pub site: FileSpan,
    /// True when the callee is a `$parameter$` expression.
    pub dynamic: bool,
}

/// Call graph analysis result.
#[derive(Debug, Clone, Default, Eq, PartialEq)]
pub struct CallGraphReport {
    /// Scripted definitions.
    pub nodes: Vec<CallGraphNode>,
    /// Calls in source order.
    pub edges: Vec<CallGraphEdge>,
    /// Calls made outside scripted definitions.
    pub roots: usize,
    /// Definitions reachable from a root.
    pub reachable: usize,
    /// Definitions not reachable from any root (names).
    pub dead: Vec<Name>,
    /// Calls whose callee contains `$`.
    pub dynamic_calls: usize,
    /// Files scanned.
    pub files: usize,
}

impl CallGraphReport {
    /// Serialises the report, resolving file handles through `project`.
    ///
    /// # Errors
    ///
    /// Returns the serialisation error.
    pub fn to_json_pretty(&self, project: &Project) -> serde_json::Result<String> {
        serde_json::to_string_pretty(&self.to_value(project))
    }

    /// Builds the documented JSON shape, with paths and layer labels at the boundary.
    #[must_use]
    pub fn to_value(&self, project: &Project) -> Value {
        let nodes: Vec<Value> = self
            .nodes
            .iter()
            .map(|node| {
                json!({
                    "name": node.name,
                    "kind": node.kind.as_str(),
                    "layer": layer_label(project, node.site),
                    "path": path_of(project, node.site),
                    "span": span_value(node.site),
                })
            })
            .collect();
        let edges: Vec<Value> = self
            .edges
            .iter()
            .map(|edge| {
                json!({
                    "caller": edge.caller,
                    "callee": edge.callee,
                    "path": path_of(project, edge.site),
                    "span": span_value(edge.site),
                    "dynamic": edge.dynamic,
                })
            })
            .collect();
        json!({
            "nodes": nodes,
            "edges": edges,
            "roots": self.roots,
            "reachable": self.reachable,
            "dead": self.dead.iter().map(Name::as_str).collect::<Vec<_>>(),
            "dynamic_calls": self.dynamic_calls,
            "files": self.files,
        })
    }
}

/// Builds the scripted effect/trigger call graph for a project.
///
/// # Errors
///
/// Fails when a project file cannot be read.
pub fn build_call_graph(
    project: &Project,
    schema: &Schema,
    index: &ContentDb,
) -> Result<CallGraphReport, ResolveError> {
    build_call_graph_with(project, schema, index, None, &RealFiles)
}

/// Builds the call graph reusing syntax trees parsed by an earlier stage.
///
/// # Errors
///
/// Fails when a file has no cached tree and cannot be read.
pub fn build_call_graph_cached(
    project: &Project,
    schema: &Schema,
    index: &ContentDb,
    parses: &HashMap<FileId, Parse>,
    reader: &dyn FileReader,
) -> Result<CallGraphReport, ResolveError> {
    build_call_graph_with(project, schema, index, Some(parses), reader)
}

fn build_call_graph_with(
    project: &Project,
    schema: &Schema,
    index: &ContentDb,
    parses: Option<&HashMap<FileId, Parse>>,
    reader: &dyn FileReader,
) -> Result<CallGraphReport, ResolveError> {
    let mut kinds: HashMap<Name, CallableKind> = HashMap::new();
    let mut nodes_by_name: BTreeMap<Name, CallGraphNode> = BTreeMap::new();
    let mut definition_starts: HashMap<(FileId, u32), Name> = HashMap::new();
    for (type_name, kind) in [
        ("scripted_effect", CallableKind::ScriptedEffect),
        ("scripted_trigger", CallableKind::ScriptedTrigger),
    ] {
        let Some(definitions) = index.symbols_of(type_name) else {
            continue;
        };
        for (name, locations) in definitions {
            kinds.insert(name.clone(), kind);
            for location in locations {
                definition_starts.insert(
                    (location.site.file, location.site.span.start()),
                    name.clone(),
                );
                nodes_by_name
                    .entry(name.clone())
                    .or_insert_with(|| CallGraphNode {
                        name: name.clone(),
                        kind,
                        site: location.site,
                    });
            }
        }
    }
    let scripted_effects: HashSet<Name> = kinds
        .iter()
        .filter(|(_, kind)| **kind == CallableKind::ScriptedEffect)
        .map(|(name, _)| name.clone())
        .collect();
    let scripted_triggers: HashSet<Name> = kinds
        .iter()
        .filter(|(_, kind)| **kind == CallableKind::ScriptedTrigger)
        .map(|(name, _)| name.clone())
        .collect();
    let lowerer = Lowerer::new(schema, &scripted_effects, &scripted_triggers);
    let starts_by_file = starts_by_file(index);
    let empty = HashSet::new();

    let mut report = CallGraphReport::default();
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
                kinds: &kinds,
                definition_starts: &definition_starts,
                report: &mut report,
                hir: &hir,
            };
            for &root in hir.roots() {
                walker.walk_item(root, None);
            }
        })?;
    }

    let reachable = reachable_names(&report);
    report.reachable = reachable.len();
    report.dead = nodes_by_name
        .keys()
        .filter(|name| !reachable.contains(*name))
        .cloned()
        .collect();
    report.nodes = nodes_by_name.into_values().collect();
    Ok(report)
}

fn path_of(project: &Project, site: FileSpan) -> &str {
    project
        .files()
        .get(site.file)
        .map_or("", |file| file.relative.as_str())
}

fn layer_label(project: &Project, site: FileSpan) -> &str {
    project
        .files()
        .get(site.file)
        .and_then(|file| project.layer_label(file.layer))
        .map_or("unknown", Name::as_str)
}

fn span_value(site: FileSpan) -> Value {
    json!([site.span.start(), site.span.end()])
}

fn reachable_names(report: &CallGraphReport) -> HashSet<Name> {
    let mut adjacency: HashMap<Name, Vec<Name>> = HashMap::new();
    let mut roots: Vec<Name> = Vec::new();
    for edge in &report.edges {
        match &edge.caller {
            Some(caller) => adjacency
                .entry(caller.clone())
                .or_default()
                .push(edge.callee.clone()),
            None => roots.push(edge.callee.clone()),
        }
    }
    let mut reachable: HashSet<Name> = roots.iter().cloned().collect();
    let mut queue: VecDeque<Name> = roots.into();
    while let Some(current) = queue.pop_front() {
        if let Some(next) = adjacency.get(&current) {
            for target in next {
                if reachable.insert(target.clone()) {
                    queue.push_back(target.clone());
                }
            }
        }
    }
    reachable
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

fn root_context_for(relative: &str) -> Context {
    if relative.contains("common/scripted_effects/") {
        Context::Effect
    } else if relative.contains("common/scripted_triggers/") {
        Context::Trigger
    } else {
        Context::Data
    }
}

struct Walker<'a> {
    file: FileId,
    kinds: &'a HashMap<Name, CallableKind>,
    definition_starts: &'a HashMap<(FileId, u32), Name>,
    report: &'a mut CallGraphReport,
    hir: &'a HirFile,
}

impl Walker<'_> {
    fn walk_item(&mut self, id: HirId, caller: Option<&Name>) {
        match self.hir.arena().node(id) {
            Some(HirNode::Statement(statement)) => self.walk_statement(statement, caller),
            Some(HirNode::Block(block)) => {
                for &item in &block.items {
                    self.walk_item(item, caller);
                }
            }
            Some(HirNode::Atom(_)) | None => {}
        }
    }

    fn walk_statement(&mut self, statement: &HirStatement, caller: Option<&Name>) {
        let start = statement.span.start();
        if let Some(name) = self.definition_starts.get(&(self.file, start)) {
            if let Some(block) = statement.block_id() {
                for &item in self.hir.arena().items(block) {
                    self.walk_item(item, Some(name));
                }
            }
            return;
        }
        if let Some(block) = statement.block_id() {
            self.record_call(statement, caller);
            for &item in self.hir.arena().items(block) {
                self.walk_item(item, caller);
            }
        } else {
            self.record_call(statement, caller);
        }
    }

    fn record_call(&mut self, statement: &HirStatement, caller: Option<&Name>) {
        let key = statement
            .schema_key
            .as_deref()
            .unwrap_or(statement.key.as_str());
        let dynamic = key.contains('$');
        if !dynamic && !self.kinds.contains_key(key) {
            return;
        }
        self.report.edges.push(CallGraphEdge {
            caller: caller.cloned(),
            callee: Name::new(key),
            site: FileSpan::new(self.file, statement.span),
            dynamic,
        });
        if dynamic {
            self.report.dynamic_calls = self.report.dynamic_calls.saturating_add(1);
        } else if caller.is_none() {
            self.report.roots = self.report.roots.saturating_add(1);
        }
    }
}
