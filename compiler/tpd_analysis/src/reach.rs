//! Focus reachability over `prerequisite` edges.
//!
//! Focuses without prerequisites are roots; every focus reachable from a root through
//! prerequisite edges counts as reachable. Remaining focuses are either dead content or hang
//! off a missing or cyclic prerequisite chain.

use std::collections::{HashMap, HashSet, VecDeque};

use serde_json::{Value, json};
use tpd_project::Project;
use tpd_span::{FileSpan, Name};
use tpd_syntax::{AstNode, SourceFile, parse_pdx};

use crate::error::AnalysisError;
use crate::util::{field_atom, text_span};

/// One focus definition relevant for reachability.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct FocusInfo {
    /// Focus id.
    pub id: Name,
    /// Owning focus tree id.
    pub tree: Name,
    /// Direct prerequisite focus ids.
    pub prerequisites: Vec<Name>,
    /// File and byte range of the definition.
    pub site: FileSpan,
}

/// Reachability summary for all focus trees.
#[derive(Debug, Clone, Default, Eq, PartialEq)]
pub struct FocusReachability {
    /// Number of focus trees.
    pub trees: usize,
    /// Number of focus definitions.
    pub focus_count: usize,
    /// Focuses without prerequisites.
    pub roots: usize,
    /// Focuses reachable from a root.
    pub reachable: usize,
    /// Focuses not reachable (dead content candidates).
    pub unreachable: Vec<FocusInfo>,
}

impl FocusReachability {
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
        let unreachable: Vec<Value> = self
            .unreachable
            .iter()
            .map(|focus| {
                json!({
                    "id": focus.id,
                    "tree": focus.tree,
                    "prerequisites": focus.prerequisites.iter().map(Name::as_str).collect::<Vec<_>>(),
                    "path": path_of(project, focus.site),
                    "span": [focus.site.span.start(), focus.site.span.end()],
                })
            })
            .collect();
        json!({
            "trees": self.trees,
            "focus_count": self.focus_count,
            "roots": self.roots,
            "reachable": self.reachable,
            "unreachable": unreachable,
        })
    }
}

fn path_of(project: &Project, site: FileSpan) -> &str {
    project
        .files()
        .get(site.file)
        .map_or("", |file| file.relative.as_str())
}

/// Analyses focus reachability for a project.
///
/// # Errors
///
/// Fails when a national-focus file cannot be read.
pub fn focus_reachability(project: &Project) -> Result<FocusReachability, AnalysisError> {
    let mut focuses: Vec<FocusInfo> = Vec::new();
    let mut trees = 0_usize;

    for file in project.files().files() {
        let relative = &file.relative;
        if !relative.as_str().starts_with("common/national_focus/")
            || !relative.as_str().ends_with(".txt")
        {
            continue;
        }
        let bytes = std::fs::read(&file.path).map_err(|source| AnalysisError::Io {
            path: file.path.clone(),
            source,
        })?;
        let parse = parse_pdx(&bytes);
        let Some(source) = SourceFile::cast(parse.syntax()) else {
            continue;
        };
        for statement in source.statements() {
            if !statement.key_is("focus_tree") {
                continue;
            }
            let Some(block) = statement.block() else {
                continue;
            };
            trees = trees.saturating_add(1);
            let tree = field_atom(&block, "id").unwrap_or_else(|| Name::new("<unnamed>"));
            for child in block.statements() {
                if !child.key_is("focus") {
                    continue;
                }
                let Some(focus_block) = child.block() else {
                    continue;
                };
                let Some(id) = field_atom(&focus_block, "id") else {
                    continue;
                };
                let mut prerequisites = Vec::new();
                for prerequisite in focus_block.statements() {
                    if !prerequisite.key_is("prerequisite") {
                        continue;
                    }
                    let Some(prerequisite_block) = prerequisite.block() else {
                        continue;
                    };
                    for edge in prerequisite_block.statements() {
                        if !(edge.key_is("focus") || edge.key_is("shared_focus")) {
                            continue;
                        }
                        if let Some(value) = edge.value() {
                            let target = tpd_hir::clean_atom(&value.text());
                            if !target.is_empty() {
                                prerequisites.push(target);
                            }
                        }
                    }
                }
                focuses.push(FocusInfo {
                    id,
                    tree: tree.clone(),
                    prerequisites,
                    site: FileSpan::new(file.id, text_span(child.syntax())),
                });
            }
        }
    }

    let by_id: HashMap<&str, usize> = focuses
        .iter()
        .enumerate()
        .map(|(index, focus)| (focus.id.as_str(), index))
        .collect();
    let mut roots: Vec<usize> = Vec::new();
    let mut dependents: HashMap<usize, Vec<usize>> = HashMap::new();
    for (index, focus) in focuses.iter().enumerate() {
        for prerequisite in &focus.prerequisites {
            if let Some(prerequisite_index) = by_id.get(prerequisite.as_str()) {
                dependents
                    .entry(*prerequisite_index)
                    .or_default()
                    .push(index);
            }
        }
        // A focus is a root only when it declares no prerequisite at all; prerequisites to
        // missing focuses make the focus unreachable instead of promoting it to a root.
        if focus.prerequisites.is_empty() {
            roots.push(index);
        }
    }

    let mut reachable: HashSet<usize> = HashSet::new();
    let mut queue: VecDeque<usize> = roots.iter().copied().collect();
    while let Some(current) = queue.pop_front() {
        if !reachable.insert(current) {
            continue;
        }
        if let Some(children) = dependents.get(&current) {
            for child in children {
                if !reachable.contains(child) {
                    queue.push_back(*child);
                }
            }
        }
    }

    let mut unreachable: Vec<FocusInfo> = focuses
        .iter()
        .enumerate()
        .filter(|(index, _)| !reachable.contains(index))
        .map(|(_, focus)| focus.clone())
        .collect();
    unreachable.sort_by_key(|focus| focus.site);

    Ok(FocusReachability {
        trees,
        focus_count: focuses.len(),
        roots: roots.len(),
        reachable: reachable.len(),
        unreachable,
    })
}
