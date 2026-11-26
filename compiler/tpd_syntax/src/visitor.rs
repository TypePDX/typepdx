//! Depth-first traversal of the syntax tree.
//!
//! Later stages implement [`Visitor`] to collect facts without depending on rowan's
//! traversal APIs. Traversal is explicit and depth-first; every node and token is visited
//! exactly once.

use crate::syntax_kind::{SyntaxNode, SyntaxToken};

/// Callback interface for tree traversal.
///
/// All methods default to doing nothing, so visitors only implement the events they care
/// about.
pub trait Visitor {
    /// Called before a node's children are visited.
    fn enter_node(&mut self, _node: &SyntaxNode) {}

    /// Called after a node's children have been visited.
    fn leave_node(&mut self, _node: &SyntaxNode) {}

    /// Called for every token, including trivia.
    fn token(&mut self, _token: &SyntaxToken) {}
}

/// Walks a tree depth-first, calling `visitor` for nodes and tokens.
pub fn walk(node: &SyntaxNode, visitor: &mut impl Visitor) {
    visitor.enter_node(node);
    for element in node.children_with_tokens() {
        match element {
            rowan::NodeOrToken::Node(child) => walk(&child, visitor),
            rowan::NodeOrToken::Token(token) => visitor.token(&token),
        }
    }
    visitor.leave_node(node);
}
