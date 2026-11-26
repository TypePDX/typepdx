//! Debug rendering of the lossless CST for `typepdx parse --tree` and tests.

use std::fmt::Write;

use crate::syntax_kind::SyntaxNode;

/// Renders the tree as indented `Kind@range` lines.
#[must_use]
pub fn debug_tree(node: &SyntaxNode) -> String {
    let mut out = String::new();
    write_node(node, 0, &mut out);
    out
}

fn write_node(node: &SyntaxNode, level: usize, out: &mut String) {
    let indent = "  ".repeat(level);
    let _ = writeln!(out, "{indent}{:?}@{:?}", node.kind(), node.text_range());
    for child in node.children_with_tokens() {
        match child {
            rowan::NodeOrToken::Node(child) => write_node(&child, level + 1, out),
            rowan::NodeOrToken::Token(token) => {
                let indent = "  ".repeat(level + 1);
                let _ = writeln!(
                    out,
                    "{indent}{:?}@{:?} {:?}",
                    token.kind(),
                    token.text_range(),
                    token.text()
                );
            }
        }
    }
}
