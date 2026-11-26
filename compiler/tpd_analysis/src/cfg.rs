//! Basic-block control-flow graphs for effect bodies.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use tpd_span::Name;

mod build;

pub use build::build_cfg;

/// Kind of a basic block.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockKind {
    /// Function entry.
    Entry,
    /// Function exit.
    Exit,
    /// Linear sequence of effect calls.
    Call,
    /// Conditional branch (`if`/`else_if`/`else`).
    Branch,
    /// `random_list`/`random` dispatch.
    Random,
    /// Iterator body (`every_*`, `any_*`, ...).
    Iterator,
    /// `while` loop.
    Loop,
    /// Control-flow merge point.
    Merge,
}

impl BlockKind {
    /// Short label for DOT rendering.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Entry => "entry",
            Self::Exit => "exit",
            Self::Call => "call",
            Self::Branch => "branch",
            Self::Random => "random",
            Self::Iterator => "iterator",
            Self::Loop => "loop",
            Self::Merge => "merge",
        }
    }
}

/// One effect statement inside a block.
#[derive(Debug, Clone, Eq, PartialEq, Serialize, Deserialize)]
pub struct CfgStatement {
    /// Statement key.
    pub key: Name,
    /// HIR context (`effect`/`trigger`/`data`).
    pub context: String,
    /// Current scope, when known.
    pub scope: Option<Name>,
    /// Byte start in the source file.
    pub start: usize,
    /// Byte end in the source file.
    pub end: usize,
}

/// Edge kind between basic blocks.
#[derive(Debug, Clone, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EdgeKind {
    /// Fall-through.
    Next,
    /// Branch taken.
    True,
    /// Branch not taken.
    False,
    /// Dispatch/loop body entry.
    Body,
    /// Dispatch/loop exit.
    Exit,
    /// Labelled dispatch edge (random cases).
    Label(String),
}

/// Directed edge.
#[derive(Debug, Clone, Eq, PartialEq, Serialize, Deserialize)]
pub struct Edge {
    /// Source block id.
    pub from: u32,
    /// Target block id.
    pub to: u32,
    /// Edge kind.
    pub kind: EdgeKind,
}

/// One basic block.
#[derive(Debug, Clone, Eq, PartialEq, Serialize, Deserialize)]
pub struct BasicBlock {
    /// Block id.
    pub id: u32,
    /// Block kind.
    pub kind: BlockKind,
    /// Display label.
    pub label: String,
    /// Linear statements.
    pub statements: Vec<CfgStatement>,
    /// Branch condition source text (`limit = { ... }`), when the block branches.
    pub condition: Option<String>,
    /// Random-case weight or label, when the block is a weighted random case.
    pub weight: Option<String>,
    /// Source byte start (0 for synthetic blocks).
    pub start: usize,
    /// Source byte end.
    pub end: usize,
}

/// Control-flow graph of an effect body.
#[derive(Debug, Clone, Eq, PartialEq, Serialize, Deserialize)]
pub struct Graph {
    /// Entry block id.
    pub entry: u32,
    /// Exit block id.
    pub exit: u32,
    /// Basic blocks.
    pub blocks: Vec<BasicBlock>,
    /// Edges.
    pub edges: Vec<Edge>,
}

impl Graph {
    /// Graphviz DOT rendering.
    #[must_use]
    pub fn to_dot(&self) -> String {
        let mut out = String::from("digraph effect_cfg {\n  rankdir=TB;\n");
        for block in &self.blocks {
            let shape = match block.kind {
                BlockKind::Entry | BlockKind::Exit => "oval",
                BlockKind::Branch | BlockKind::Random => "diamond",
                BlockKind::Loop | BlockKind::Iterator => "box3d",
                BlockKind::Merge => "point",
                BlockKind::Call => "box",
            };
            let mut label = format!("{} [{}]", block.label, block.kind.label());
            if !block.statements.is_empty() {
                label.push_str("\\l");
                for statement in &block.statements {
                    label.push_str(&format!("{}\\l", escape(statement.key.as_str())));
                }
            }
            if let Some(condition) = &block.condition {
                label.push_str(&format!("\\lif: {}", escape(condition)));
            }
            if let Some(weight) = &block.weight {
                label.push_str(&format!("\\lweight: {}", escape(weight)));
            }
            out.push_str(&format!(
                "  b{} [shape={shape}, label=\"{label}\"];\n",
                block.id
            ));
        }
        for edge in &self.edges {
            let label = match &edge.kind {
                EdgeKind::Next => String::new(),
                EdgeKind::True => "true".to_owned(),
                EdgeKind::False => "false".to_owned(),
                EdgeKind::Body => "body".to_owned(),
                EdgeKind::Exit => "exit".to_owned(),
                EdgeKind::Label(label) => label.clone(),
            };
            out.push_str(&format!(
                "  b{} -> b{} [label=\"{}\"];\n",
                edge.from,
                edge.to,
                escape(&label)
            ));
        }
        out.push_str("}\n");
        out
    }

    /// Pretty JSON.
    ///
    /// # Errors
    ///
    /// Returns the serialisation error.
    pub fn to_json_pretty(&self) -> serde_json::Result<String> {
        serde_json::to_string_pretty(self)
    }

    /// Number of blocks.
    #[must_use]
    pub fn block_count(&self) -> usize {
        self.blocks.len()
    }

    /// Number of edges.
    #[must_use]
    pub fn edge_count(&self) -> usize {
        self.edges.len()
    }

    /// Basic blocks that are not reachable from the entry block.
    #[must_use]
    pub fn unreachable_blocks(&self) -> Vec<u32> {
        let mut adjacency: HashMap<u32, Vec<u32>> = HashMap::new();
        for edge in &self.edges {
            adjacency.entry(edge.from).or_default().push(edge.to);
        }
        let mut reached = vec![self.entry];
        let mut seen: HashSet<u32> = HashSet::from([self.entry]);
        while let Some(current) = reached.pop() {
            if let Some(next) = adjacency.get(&current) {
                for target in next {
                    if seen.insert(*target) {
                        reached.push(*target);
                    }
                }
            }
        }
        let mut unreachable: Vec<u32> = self
            .blocks
            .iter()
            .map(|block| block.id)
            .filter(|id| !seen.contains(id))
            .collect();
        unreachable.sort_unstable();
        unreachable
    }
}

fn escape(text: &str) -> String {
    text.replace('\\', "\\\\").replace('"', "\\\"")
}
