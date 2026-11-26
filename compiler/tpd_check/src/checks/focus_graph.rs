//! Focus graph structure checks (cross-tree prerequisites, cycles, reachability).

use std::collections::{BTreeMap, HashMap, HashSet};

use tpd_resolve::FocusNode;

use crate::code::Code;
use crate::diagnostic::Diagnostic;

use super::{Check, CheckContext};

#[derive(Debug, Clone, Copy)]
pub(super) struct FocusGraph;

impl Check for FocusGraph {
    fn run(&self, context: &CheckContext<'_>, diagnostics: &mut Vec<Diagnostic>) {
        let focus_nodes = &context.resolved.focus_nodes;
        if focus_nodes.is_empty() {
            return;
        }
        let by_id: HashMap<&str, &FocusNode> = focus_nodes
            .iter()
            .map(|node| (node.id.as_str(), node))
            .collect();

        for node in focus_nodes {
            let Some(tree) = node.tree_id.as_ref() else {
                continue;
            };
            for prerequisite in &node.prerequisites {
                let Some(target) = by_id.get(prerequisite.as_str()) else {
                    continue;
                };
                let Some(target_tree) = target.tree_id.as_ref() else {
                    continue;
                };
                if target_tree != tree {
                    diagnostics.push(Diagnostic::warning(
                        Code::CrossTreePrerequisite,
                        format!(
                            "focus `{}` in tree `{tree}` has prerequisite `{prerequisite}` from tree `{target_tree}`",
                            node.id
                        ),
                        node.site,
                    ));
                }
            }
        }

        let mut trees: BTreeMap<&str, Vec<&FocusNode>> = BTreeMap::new();
        for node in focus_nodes {
            if let Some(tree) = node.tree_id.as_ref() {
                trees.entry(tree.as_str()).or_default().push(node);
            }
        }
        for (tree, nodes) in trees {
            let ids: HashSet<&str> = nodes.iter().map(|node| node.id.as_str()).collect();
            let mut internal: HashMap<&str, Vec<&str>> = HashMap::new();
            let mut reverse: HashMap<&str, Vec<&str>> = HashMap::new();
            let mut roots: Vec<&str> = Vec::new();
            for node in &nodes {
                let mut prerequisites = Vec::new();
                for prerequisite in &node.prerequisites {
                    if ids.contains(prerequisite.as_str()) {
                        prerequisites.push(prerequisite.as_str());
                    }
                }
                if prerequisites.is_empty() {
                    roots.push(node.id.as_str());
                }
                for prerequisite in &prerequisites {
                    reverse
                        .entry(prerequisite)
                        .or_default()
                        .push(node.id.as_str());
                }
                internal.insert(node.id.as_str(), prerequisites);
            }
            let mut colors: HashMap<&str, u8> = HashMap::new();
            let mut cycle_reported: HashSet<&str> = HashSet::new();
            for node in &nodes {
                detect_cycle(
                    node.id.as_str(),
                    &internal,
                    &by_id,
                    &mut colors,
                    &mut cycle_reported,
                    diagnostics,
                );
            }
            let mut reachable: HashSet<&str> = HashSet::new();
            let mut stack = roots;
            while let Some(current) = stack.pop() {
                if !reachable.insert(current) {
                    continue;
                }
                if let Some(children) = reverse.get(current) {
                    stack.extend(children.iter().copied());
                }
            }
            for node in nodes {
                if !reachable.contains(node.id.as_str())
                    && !cycle_reported.contains(node.id.as_str())
                {
                    diagnostics.push(Diagnostic::warning(
                        Code::UnreachableFocus,
                        format!(
                            "focus `{}` in tree `{tree}` is not reachable from any focus without prerequisites",
                            node.id
                        ),
                        node.site,
                    ));
                }
            }
        }
    }
}

fn detect_cycle<'a>(
    node: &'a str,
    edges: &HashMap<&'a str, Vec<&'a str>>,
    nodes: &HashMap<&'a str, &FocusNode>,
    colors: &mut HashMap<&'a str, u8>,
    reported: &mut HashSet<&'a str>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    match colors.get(node).copied().unwrap_or(0) {
        2 => return,
        1 => return,
        _ => {}
    }
    colors.insert(node, 1);
    for next in edges.get(node).into_iter().flatten() {
        let next_color = colors.get(next).copied().unwrap_or(0);
        if next_color == 1 {
            if reported.insert(next)
                && let Some(info) = nodes.get(next)
            {
                diagnostics.push(Diagnostic::warning(
                    Code::PrerequisiteCycle,
                    format!("focus prerequisite cycle detected at `{next}`"),
                    info.site,
                ));
            }
        } else {
            detect_cycle(next, edges, nodes, colors, reported, diagnostics);
        }
    }
    colors.insert(node, 2);
}
