//! Structured PDX document IR and canonical renderer.
//!
//! Generators build documents bottom-up: nested blocks are constructed as values and then
//! attached with [`PdxBlock::set_block`]. This avoids returning `&mut` into a tree while
//! keeping the renderer the only place that deals with indentation, quoting and line
//! breaks.

use tpd_syntax::{Block, FormatStyle};

/// One value in a PDX document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PdxValue {
    /// Scalar atom, quoted on render when needed.
    Atom(String),
    /// Nested block.
    Block(PdxBlock),
}

impl PdxValue {
    /// Atom from any string.
    #[must_use]
    pub fn atom(value: impl Into<String>) -> Self {
        Self::Atom(value.into())
    }

    /// Boolean atom.
    #[must_use]
    pub fn bool(value: bool) -> Self {
        Self::Atom(if value { "yes" } else { "no" }.to_owned())
    }

    /// Integer atom.
    #[must_use]
    pub fn int(value: i64) -> Self {
        Self::Atom(value.to_string())
    }

    /// Float atom with up to three decimals and trailing zeros removed.
    #[must_use]
    pub fn float(value: f64) -> Self {
        let mut text = format!("{value:.3}");
        while text.contains('.') && text.ends_with('0') {
            text.pop();
        }
        if text.ends_with('.') {
            text.pop();
        }
        Self::Atom(text)
    }
}

/// One item inside a block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PdxItem {
    /// `key = value`.
    Statement {
        /// Field key.
        key: String,
        /// Field value.
        value: PdxValue,
    },
    /// Comment line without the leading `#`.
    Comment(String),
    /// Blank line.
    Blank,
}

/// A block of items.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PdxBlock {
    items: Vec<PdxItem>,
}

impl PdxBlock {
    /// Empty block.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Builds the IR from a parsed PDX block.
    ///
    /// Statements and nested blocks are converted in source order. Atom values keep the raw
    /// token text (including quotes), so callers that interpret atoms apply their own
    /// normalisation; bare values, comments and blank lines are not statement IR and are
    /// skipped.
    #[must_use]
    pub fn from_syntax(block: &Block) -> Self {
        let mut converted = Self::default();
        for statement in block.statements() {
            let Some(key) = statement.key_token() else {
                continue;
            };
            let key = key.text().to_owned();
            if let Some(child) = statement.block() {
                converted.set_block(key, Self::from_syntax(&child));
            } else if let Some(value) = statement.value() {
                converted.set(key, PdxValue::atom(value.text().trim().to_owned()));
            }
        }
        converted
    }

    /// Adds `key = value`.
    pub fn set(&mut self, key: impl Into<String>, value: PdxValue) -> &mut Self {
        self.items.push(PdxItem::Statement {
            key: key.into(),
            value,
        });
        self
    }

    /// Adds `key = atom`.
    pub fn atom(&mut self, key: impl Into<String>, value: impl Into<String>) -> &mut Self {
        self.set(key, PdxValue::atom(value))
    }

    /// Adds `key = { block }`.
    pub fn set_block(&mut self, key: impl Into<String>, block: PdxBlock) -> &mut Self {
        self.set(key, PdxValue::Block(block))
    }

    /// Adds a comment line.
    pub fn comment(&mut self, text: impl Into<String>) -> &mut Self {
        self.items.push(PdxItem::Comment(text.into()));
        self
    }

    /// Adds a blank line.
    pub fn blank(&mut self) -> &mut Self {
        self.items.push(PdxItem::Blank);
        self
    }

    /// Items in insertion order.
    #[must_use]
    pub fn items(&self) -> &[PdxItem] {
        &self.items
    }

    /// True when the block has no items.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Renders the block as a value (`{ ... }`).
    #[must_use]
    pub fn render_value(&self) -> String {
        render_block(self, 0, FormatStyle::Tabs)
    }

    /// Renders the body without outer braces.
    #[must_use]
    pub fn render_body(&self, indent: usize, style: FormatStyle) -> String {
        let mut out = String::new();
        render_items(&self.items, indent, style, &mut out);
        out
    }
}

/// Top-level PDX document.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PdxDocument {
    items: Vec<PdxItem>,
}

impl PdxDocument {
    /// Empty document.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a top-level statement.
    pub fn set(&mut self, key: impl Into<String>, value: PdxValue) -> &mut Self {
        self.items.push(PdxItem::Statement {
            key: key.into(),
            value,
        });
        self
    }

    /// Adds a top-level `key = atom`.
    pub fn atom(&mut self, key: impl Into<String>, value: impl Into<String>) -> &mut Self {
        self.set(key, PdxValue::atom(value))
    }

    /// Adds a top-level `key = { block }`.
    pub fn set_block(&mut self, key: impl Into<String>, block: PdxBlock) -> &mut Self {
        self.set(key, PdxValue::Block(block))
    }

    /// Adds a top-level comment.
    pub fn comment(&mut self, text: impl Into<String>) -> &mut Self {
        self.items.push(PdxItem::Comment(text.into()));
        self
    }

    /// Items in insertion order.
    #[must_use]
    pub fn items(&self) -> &[PdxItem] {
        &self.items
    }

    /// Renders with tabs (project convention).
    #[must_use]
    pub fn render(&self) -> String {
        self.render_with(FormatStyle::Tabs)
    }

    /// Renders with a specific indentation style.
    #[must_use]
    pub fn render_with(&self, style: FormatStyle) -> String {
        let mut out = String::new();
        render_items(&self.items, 0, style, &mut out);
        out
    }
}

fn render_block(block: &PdxBlock, indent: usize, style: FormatStyle) -> String {
    if block.is_empty() {
        return "{ }".to_owned();
    }
    let mut out = String::from("{\n");
    render_items(&block.items, indent.saturating_add(1), style, &mut out);
    out.push_str(&indent_str(indent, style));
    out.push('}');
    out
}

fn render_items(items: &[PdxItem], indent: usize, style: FormatStyle, out: &mut String) {
    for item in items {
        match item {
            PdxItem::Blank => out.push('\n'),
            PdxItem::Comment(text) => {
                out.push_str(&indent_str(indent, style));
                out.push('#');
                let trimmed = text.trim_start_matches('#').trim();
                if !trimmed.is_empty() {
                    out.push(' ');
                    out.push_str(trimmed);
                }
                out.push('\n');
            }
            PdxItem::Statement { key, value } => {
                out.push_str(&indent_str(indent, style));
                out.push_str(key);
                out.push_str(" = ");
                match value {
                    PdxValue::Atom(atom) => out.push_str(&quote_atom(atom)),
                    PdxValue::Block(block) => {
                        out.push_str(&render_block(block, indent, style));
                    }
                }
                out.push('\n');
            }
        }
    }
}

/// Quotes an atom when PDX would otherwise split it.
#[must_use]
pub fn quote_atom(atom: &str) -> String {
    let cleaned = atom.replace('"', "'");
    let needs_quotes = cleaned.is_empty()
        || cleaned.chars().any(|character| {
            character.is_whitespace()
                || matches!(character, '#' | '{' | '}' | '=' | '"' | '[' | ']')
        });
    if needs_quotes {
        format!("\"{cleaned}\"")
    } else {
        cleaned
    }
}

fn indent_str(indent: usize, style: FormatStyle) -> String {
    let unit = match style {
        FormatStyle::Tabs => "\t",
        FormatStyle::Spaces2 => "  ",
        FormatStyle::Spaces4 => "    ",
    };
    unit.repeat(indent)
}
