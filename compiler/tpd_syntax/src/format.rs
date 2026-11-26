//! Canonical PDX script formatter.
//!
//! The formatter walks the lossless CST and normalizes layout: one statement per line,
//! `key = value`, indented blocks. Comments are preserved and formatting is idempotent;
//! the parsed structure never changes. This is deliberately separate from the verbatim
//! printer, which must not change a single byte.

use crate::ast::{AstNode, Block, SourceFile, Statement, Value};
use crate::syntax_kind::{SyntaxKind, SyntaxNode, SyntaxToken};

/// Indentation style.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FormatStyle {
    /// Tabs, the Paradox convention.
    #[default]
    Tabs,
    /// Two spaces.
    Spaces2,
    /// Four spaces.
    Spaces4,
}

impl FormatStyle {
    fn unit(self) -> &'static str {
        match self {
            Self::Tabs => "\t",
            Self::Spaces2 => "  ",
            Self::Spaces4 => "    ",
        }
    }
}

/// Canonical formatter.
#[derive(Debug, Clone, Copy, Default)]
pub struct Formatter {
    style: FormatStyle,
}

impl Formatter {
    /// Creates a formatter with the given indentation style.
    #[must_use]
    pub fn new(style: FormatStyle) -> Self {
        Self { style }
    }

    /// Formats a parsed source file.
    #[must_use]
    pub fn format(&self, source: &SourceFile) -> String {
        let mut out = String::new();
        self.format_container(source.syntax(), 0, &mut out);
        out
    }

    fn indent(&self, level: usize) -> String {
        self.style.unit().repeat(level)
    }

    fn format_container(&self, node: &SyntaxNode, level: usize, out: &mut String) {
        let mut pending_blank = false;
        for element in node.children_with_tokens() {
            match element {
                rowan::NodeOrToken::Node(child) => match child.kind() {
                    SyntaxKind::Statement => {
                        if take_pending_blank(&mut pending_blank, out) {
                            out.push('\n');
                        }
                        if let Some(statement) = Statement::cast(child) {
                            self.format_statement(&statement, level, out);
                        }
                    }
                    SyntaxKind::Block => {
                        if take_pending_blank(&mut pending_blank, out) {
                            out.push('\n');
                        }
                        if let Some(block) = Block::cast(child) {
                            self.format_block(block.syntax(), level, out);
                            out.push('\n');
                        }
                    }
                    SyntaxKind::Value => {
                        if take_pending_blank(&mut pending_blank, out) {
                            out.push('\n');
                        }
                        if let Some(value) = Value::cast(child) {
                            out.push_str(&self.indent(level));
                            out.push_str(&trimmed(value.syntax()));
                            out.push('\n');
                        }
                    }
                    _ => {}
                },
                rowan::NodeOrToken::Token(token) => match token.kind() {
                    SyntaxKind::Comment => {
                        if take_pending_blank(&mut pending_blank, out) {
                            out.push('\n');
                        }
                        out.push_str(&self.indent(level));
                        out.push_str(token.text());
                        out.push('\n');
                    }
                    SyntaxKind::Whitespace if token.text().matches('\n').count() >= 2 => {
                        pending_blank = true;
                    }
                    _ => {}
                },
            }
        }
    }

    fn format_statement(&self, statement: &Statement, level: usize, out: &mut String) {
        let mut key: Option<SyntaxToken> = None;
        let mut operator: Option<SyntaxToken> = None;
        let mut atom: Option<String> = None;
        let mut block: Option<SyntaxNode> = None;
        let mut leading_comments: Vec<SyntaxToken> = Vec::new();
        let mut trailing_comment: Option<SyntaxToken> = None;
        let mut blank_before = false;
        let mut blank_after_comments = false;
        let mut after_value = false;

        for element in statement.syntax().children_with_tokens() {
            match element {
                rowan::NodeOrToken::Node(child) => {
                    if child.kind() == SyntaxKind::Block {
                        block = Some(child);
                        after_value = true;
                    } else if child.kind() == SyntaxKind::Value && atom.is_none() {
                        atom = Some(trimmed(&child));
                        after_value = true;
                    }
                }
                rowan::NodeOrToken::Token(token) => match token.kind() {
                    SyntaxKind::Comment => {
                        if key.is_none() {
                            leading_comments.push(token);
                        } else if after_value {
                            trailing_comment = Some(token);
                        }
                    }
                    SyntaxKind::Whitespace => {
                        if key.is_none() && token.text().matches('\n').count() >= 2 {
                            if leading_comments.is_empty() {
                                blank_before = true;
                            } else {
                                blank_after_comments = true;
                            }
                        }
                    }
                    _ if key.is_none() => key = Some(token),
                    _ if operator.is_none() => operator = Some(token),
                    _ if atom.is_none() && block.is_none() => {
                        atom = Some(token.text().to_owned());
                        after_value = true;
                    }
                    _ => {}
                },
            }
        }

        if blank_before && !out.is_empty() && !out.ends_with("\n\n") {
            out.push('\n');
        }
        for comment in &leading_comments {
            out.push_str(&self.indent(level));
            out.push_str(comment.text());
            out.push('\n');
        }
        if blank_after_comments {
            out.push('\n');
        }

        out.push_str(&self.indent(level));
        out.push_str(key.as_ref().map_or("", SyntaxToken::text));
        if let Some(operator) = &operator {
            out.push(' ');
            out.push_str(operator.text());
        }
        if let Some(atom) = atom {
            out.push(' ');
            out.push_str(&atom);
        } else if let Some(block) = block {
            out.push(' ');
            self.format_block(&block, level, out);
        }
        if let Some(comment) = &trailing_comment {
            out.push(' ');
            out.push_str(comment.text());
        }
        out.push('\n');
    }

    fn format_block(&self, block: &SyntaxNode, level: usize, out: &mut String) {
        let has_comment = block
            .descendants_with_tokens()
            .any(|element| element.kind() == SyntaxKind::Comment);
        let empty = block.children().next().is_none() && !has_comment;
        if empty {
            out.push_str("{ }");
            return;
        }
        out.push_str("{\n");
        self.format_container(block, level + 1, out);
        out.push_str(&self.indent(level));
        out.push('}');
    }
}

/// Formats a parsed file with the default style.
#[must_use]
pub fn format_source(source: &SourceFile) -> String {
    Formatter::default().format(source)
}

/// Returns whether a blank line is pending before the next item.
///
/// Consumes the flag and appends nothing itself; the caller decides whether the output
/// already ends with an empty line.
fn take_pending_blank(pending: &mut bool, out: &str) -> bool {
    let should_emit = *pending && !out.is_empty() && !out.ends_with("\n\n");
    *pending = false;
    should_emit
}

fn trimmed(node: &SyntaxNode) -> String {
    node.text().to_string().trim().to_owned()
}
