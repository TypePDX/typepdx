//! Typed AST facade over the lossless CST.
//!
//! AST nodes are thin wrappers around syntax nodes. Navigation skips trivia and does not
//! interpret game semantics; schema-aware classification happens in higher layers. The
//! facade deliberately avoids allocating strings: callers that need text use the token
//! APIs, which borrow from the tree.

use crate::syntax_kind::{SyntaxKind, SyntaxNode, SyntaxToken};

/// A typed wrapper around a syntax node.
pub trait AstNode: Sized {
    /// Whether a node of this kind can be cast to `Self`.
    fn can_cast(kind: SyntaxKind) -> bool;

    /// Casts a syntax node when its kind matches.
    fn cast(node: SyntaxNode) -> Option<Self> {
        if Self::can_cast(node.kind()) {
            Some(Self::from_node(node))
        } else {
            None
        }
    }

    /// Wraps a node without checking its kind.
    fn from_node(node: SyntaxNode) -> Self;

    /// The underlying syntax node.
    fn syntax(&self) -> &SyntaxNode;
}

macro_rules! ast_node {
    ($(#[$meta:meta])* $name:ident => $kind:ident) => {
        $(#[$meta])*
        #[derive(Debug, Clone, PartialEq, Eq, Hash)]
        pub struct $name {
            syntax: SyntaxNode,
        }

        impl AstNode for $name {
            fn can_cast(kind: SyntaxKind) -> bool {
                kind == SyntaxKind::$kind
            }

            fn from_node(syntax: SyntaxNode) -> Self {
                Self { syntax }
            }

            fn syntax(&self) -> &SyntaxNode {
                &self.syntax
            }
        }
    };
}

ast_node!(
    /// Root node of a parsed file.
    SourceFile => SourceFile
);
ast_node!(
    /// `key operator value`.
    Statement => Statement
);
ast_node!(
    /// A single value (atom or CWT union).
    Value => Value
);
ast_node!(
    /// A `{ … }` block.
    Block => Block
);

impl SourceFile {
    /// Top-level statements.
    pub fn statements(&self) -> impl Iterator<Item = Statement> + '_ {
        self.syntax.children().filter_map(Statement::cast)
    }

    /// All top-level elements (statements and bare values).
    pub fn elements(&self) -> impl Iterator<Item = SyntaxNode> + '_ {
        self.syntax.children()
    }
}

impl Block {
    /// Child elements (statements, nested blocks, bare values).
    pub fn elements(&self) -> impl Iterator<Item = SyntaxNode> + '_ {
        self.syntax.children()
    }

    /// Child statements only.
    pub fn statements(&self) -> impl Iterator<Item = Statement> + '_ {
        self.syntax.children().filter_map(Statement::cast)
    }
}

impl Statement {
    /// First non-trivia token, which is the statement key.
    #[must_use]
    pub fn key_token(&self) -> Option<SyntaxToken> {
        self.syntax
            .children_with_tokens()
            .filter_map(|element| element.into_token())
            .find(|token| !token.kind().is_trivia())
    }

    /// True when the first token of the statement is exactly `key`.
    #[must_use]
    pub fn key_is(&self, key: &str) -> bool {
        self.key_token().is_some_and(|token| token.text() == key)
    }

    /// The operator token (`=`, `==`, `>=`, ...).
    #[must_use]
    pub fn operator_token(&self) -> Option<SyntaxToken> {
        self.syntax
            .children_with_tokens()
            .filter_map(|element| element.into_token())
            .find(|token| token.kind().is_operator())
    }

    /// The value child when the statement uses an atom value.
    #[must_use]
    pub fn value(&self) -> Option<Value> {
        self.syntax.children().find_map(Value::cast)
    }

    /// The block child when the statement uses a block value.
    #[must_use]
    pub fn block(&self) -> Option<Block> {
        self.syntax.children().find_map(Block::cast)
    }

    /// True when the statement's value is a block.
    #[must_use]
    pub fn has_block(&self) -> bool {
        self.block().is_some()
    }
}

impl Value {
    /// First non-trivia token of the value.
    #[must_use]
    pub fn atom_token(&self) -> Option<SyntaxToken> {
        self.syntax
            .descendants_with_tokens()
            .filter_map(|element| element.into_token())
            .find(|token| !token.kind().is_trivia())
    }

    /// Concatenated text of all non-trivia tokens (for example `a|b` in CWT mode).
    ///
    /// Allocates one string; use [`Value::atom_token`] on hot paths.
    #[must_use]
    pub fn text(&self) -> String {
        self.syntax
            .descendants_with_tokens()
            .filter_map(|element| element.into_token())
            .filter(|token| !token.kind().is_trivia())
            .map(|token| token.text().to_owned())
            .collect()
    }
}
