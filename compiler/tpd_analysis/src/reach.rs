//! Focus reachability over `prerequisite` edges.
//!
//! Focuses without prerequisites are roots; every focus reachable from a root through
//! prerequisite edges counts as reachable. Remaining focuses are either dead content or hang
//! off a missing or cyclic prerequisite chain.
//!
//! Shared focuses are defined outside focus trees (`shared_focus = { id = ... }` at the top
//! level) and enter a tree through `shared_focus = <id>` inclusions. The engine makes the
//! whole branch connected to an included shared focus (through prerequisite and
//! relative-position links) available with the tree, so those definitions act as additional
//! roots. A focus whose prerequisite is an included shared focus is therefore reachable.
//! They are not focus definitions themselves and stay out of the report counters; only their
//! anchoring effect on inline focuses is reported. The structural graph stays project-wide,
//! as before, so cross-tree prerequisite edges are not reported here (`TPD3002` covers them).

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

use serde_json::{Value, json};
use tpd_project::Project;
use tpd_span::{FileSpan, Name};
use tpd_syntax::{AstNode, Block, SourceFile, parse_pdx};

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

/// Definition of a shared focus, used to follow the branch an inclusion makes available.
#[derive(Debug, Clone, Default, Eq, PartialEq)]
struct SharedFocusDef {
    /// Direct prerequisite focus ids.
    prerequisites: Vec<Name>,
    /// Focus this definition is positioned relative to.
    relative_position: Option<Name>,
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
    let mut included: Vec<Name> = Vec::new();
    let mut shared_defs: BTreeMap<Name, SharedFocusDef> = BTreeMap::new();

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
            if statement.key_is("focus_tree") {
                let Some(block) = statement.block() else {
                    continue;
                };
                trees = trees.saturating_add(1);
                let tree = field_atom(&block, "id").unwrap_or_else(|| Name::new("<unnamed>"));
                for child in block.statements() {
                    if child.key_is("focus") {
                        let Some(focus_block) = child.block() else {
                            continue;
                        };
                        let Some(id) = field_atom(&focus_block, "id") else {
                            continue;
                        };
                        focuses.push(FocusInfo {
                            id,
                            tree: tree.clone(),
                            prerequisites: prerequisites_of(&focus_block),
                            site: FileSpan::new(file.id, text_span(child.syntax())),
                        });
                    } else if child.key_is("shared_focus")
                        && let Some(value) = child.value()
                    {
                        let target = tpd_hir::clean_atom(&value.text());
                        if !target.is_empty() {
                            included.push(target);
                        }
                    }
                }
            } else if statement.key_is("shared_focus") {
                let Some(block) = statement.block() else {
                    continue;
                };
                let Some(id) = field_atom(&block, "id") else {
                    continue;
                };
                let definition = SharedFocusDef {
                    prerequisites: prerequisites_of(&block),
                    relative_position: field_atom(&block, "relative_position_id"),
                };
                // A shared focus id is global; keep the first definition when layers define
                // the same id twice, matching the project's first-writer file order.
                shared_defs.entry(id).or_insert(definition);
            }
        }
    }

    let branch = shared_branch(&included, &shared_defs, &branch_links(&shared_defs));
    let by_id: HashMap<&str, usize> = focuses
        .iter()
        .enumerate()
        .map(|(index, focus)| (focus.id.as_str(), index))
        .collect();

    let mut roots = 0_usize;
    let mut dependents: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut reached: HashSet<&str> = HashSet::new();
    let mut queue: VecDeque<&str> = VecDeque::new();
    for focus in &focuses {
        if focus.prerequisites.is_empty() {
            roots = roots.saturating_add(1);
            if reached.insert(focus.id.as_str()) {
                queue.push_back(focus.id.as_str());
            }
            continue;
        }
        for prerequisite in &focus.prerequisites {
            if by_id.contains_key(prerequisite.as_str()) || branch.contains(prerequisite) {
                dependents
                    .entry(prerequisite.as_str())
                    .or_default()
                    .push(focus.id.as_str());
            }
        }
    }
    // The included shared-focus branch is available as soon as its tree is active, so its
    // members seed the walk just like prerequisite-free focuses do.
    let mut anchors: Vec<&str> = branch.iter().map(Name::as_str).collect();
    anchors.sort_unstable();
    for anchor in anchors {
        if reached.insert(anchor) {
            queue.push_back(anchor);
        }
    }
    while let Some(current) = queue.pop_front() {
        let Some(children) = dependents.get(current) else {
            continue;
        };
        for child in children {
            if reached.insert(child) {
                queue.push_back(*child);
            }
        }
    }

    let mut unreachable: Vec<FocusInfo> = focuses
        .iter()
        .filter(|focus| !reached.contains(focus.id.as_str()))
        .cloned()
        .collect();
    unreachable.sort_by_key(|focus| focus.site);

    Ok(FocusReachability {
        trees,
        focus_count: focuses.len(),
        roots,
        reachable: focuses.len().saturating_sub(unreachable.len()),
        unreachable,
    })
}

/// Direct prerequisite ids of a focus or shared-focus definition.
fn prerequisites_of(block: &Block) -> Vec<Name> {
    let mut prerequisites = Vec::new();
    for prerequisite in block.statements() {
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
    prerequisites
}

/// Undirected links between shared focuses: prerequisite and relative-position edges both tie
/// a definition to the branch the engine adds to a tree as a unit.
fn branch_links(defs: &BTreeMap<Name, SharedFocusDef>) -> HashMap<Name, Vec<Name>> {
    let mut links: HashMap<Name, Vec<Name>> = HashMap::new();
    for (id, definition) in defs {
        for target in &definition.prerequisites {
            if defs.contains_key(target) {
                links.entry(id.clone()).or_default().push(target.clone());
                links.entry(target.clone()).or_default().push(id.clone());
            }
        }
        if let Some(target) = &definition.relative_position
            && defs.contains_key(target)
        {
            links.entry(id.clone()).or_default().push(target.clone());
            links.entry(target.clone()).or_default().push(id.clone());
        }
    }
    links
}

/// Shared focuses made available by the tree inclusions: seeds plus their connected branch.
fn shared_branch(
    seeds: &[Name],
    defs: &BTreeMap<Name, SharedFocusDef>,
    links: &HashMap<Name, Vec<Name>>,
) -> HashSet<Name> {
    let mut branch: HashSet<Name> = HashSet::new();
    let mut queue: VecDeque<Name> = seeds
        .iter()
        .filter(|seed| defs.contains_key(*seed))
        .cloned()
        .collect();
    while let Some(current) = queue.pop_front() {
        if !branch.insert(current.clone()) {
            continue;
        }
        if let Some(neighbours) = links.get(&current) {
            for neighbour in neighbours {
                if !branch.contains(neighbour) {
                    queue.push_back(neighbour.clone());
                }
            }
        }
    }
    branch
}
