//! Parsed typed-declaration bodies and PDX body helpers.
//!
//! The `.tpd` parser hands every captured body text to [`parse_body`], which parses the PDX
//! wrapper exactly once. The result keeps both the owned [`PdxBlock`] IR (consumed by
//! validation and patch planning) and the source layout (used to emit byte-identical
//! generated files without reparsing).

use tpd_edit::ir::{PdxBlock, PdxItem, PdxValue};
use tpd_hir::clean_atom;
use tpd_span::{Name, Span};
use tpd_syntax::{AstNode, Block, SourceFile, SyntaxKind, Value, parse_pdx};

/// Wrapper prefix used to parse a raw typed body as one PDX statement.
const WRAPPER_PREFIX: &str = "tpd_body = { ";

/// Wrapper suffix used to parse a raw typed body as one PDX statement.
const WRAPPER_SUFFIX: &str = " }";

/// Owned representation of one typed declaration body.
///
/// [`Body::block`] is the parsed statement IR; [`Body::text`] keeps the body text so
/// renderers can preserve the author's layout byte for byte. Bodies that are not valid PDX
/// keep [`Body::text`] and report `block() == None`, which validation turns into the same
/// `InvalidBody` diagnostic as before.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct Body {
    block: Option<PdxBlock>,
    text: String,
    span: Span,
    items: Vec<BodyItem>,
}

impl Body {
    /// Parsed statement IR; `None` when the body text is not valid PDX.
    #[must_use]
    pub fn block(&self) -> Option<&PdxBlock> {
        self.block.as_ref()
    }

    /// Body text between the outer braces (`//` comments normalised to `#`).
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Byte span of the body text in the `.tpd` source.
    #[must_use]
    pub fn span(&self) -> Span {
        self.span
    }

    /// True when the body text parsed as PDX.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.block.is_some()
    }

    /// Top-level layout elements in source order.
    pub(crate) fn items(&self) -> &[BodyItem] {
        &self.items
    }

    /// A body that was omitted from the surface syntax (for example a bare `option`).
    pub(crate) fn empty(span: Span) -> Self {
        Self {
            block: Some(PdxBlock::new()),
            text: String::new(),
            span,
            items: Vec::new(),
        }
    }

    fn invalid(text: String, span: Span) -> Self {
        Self {
            block: None,
            text,
            span,
            items: Vec::new(),
        }
    }
}

/// One top-level layout element retained from the body parse.
#[derive(Debug, Clone, Eq, PartialEq)]
pub(crate) enum BodyItem {
    /// A `key operator value` statement.
    Statement {
        /// Statement key token text.
        key: String,
        /// Start byte of the statement text in [`Body::text`].
        start: usize,
        /// End byte of the statement text in [`Body::text`].
        end: usize,
        /// Text range of the value block, leading trivia included.
        block: Option<(usize, usize)>,
        /// Inner text range when the block text starts with `{` directly.
        ///
        /// `None` mirrors a block whose text started with trivia; renderers that rewrite the
        /// block then emit an empty inner body, matching the original CST behaviour.
        inner: Option<(usize, usize)>,
    },
    /// A bare value or comment; retained so reference diagnostics keep source order.
    Fragment {
        /// Start byte in [`Body::text`].
        start: usize,
        /// End byte in [`Body::text`].
        end: usize,
    },
}

/// Parses one captured body text into its owned representation.
pub(crate) fn parse_body(text: &str, span: Span) -> Body {
    let normalized = normalize_comments(text);
    if normalized.trim().is_empty() {
        return Body {
            block: Some(PdxBlock::new()),
            text: normalized,
            span,
            items: Vec::new(),
        };
    }
    let wrapper = format!("{WRAPPER_PREFIX}{normalized}{WRAPPER_SUFFIX}");
    let parse = parse_pdx(wrapper.as_bytes());
    if !parse.errors().is_empty() {
        return Body::invalid(normalized, span);
    }
    let Some(source) = SourceFile::cast(parse.syntax()) else {
        return Body::invalid(normalized, span);
    };
    let Some(root) = source.statements().next() else {
        return Body::invalid(normalized, span);
    };
    let Some(block) = root.block() else {
        return Body::invalid(normalized, span);
    };
    let body_start = WRAPPER_PREFIX.len();
    let body_end = body_start.saturating_add(normalized.len());
    let items = body_items(&block, &wrapper, body_start, body_end);
    Body {
        block: Some(PdxBlock::from_syntax(&block)),
        text: normalized,
        span,
        items,
    }
}

fn body_items(block: &Block, wrapper: &str, body_start: usize, body_end: usize) -> Vec<BodyItem> {
    let mut items = Vec::new();
    for element in block.syntax().children_with_tokens() {
        if let Some(node) = element.clone().into_node() {
            let range = node.text_range();
            let start = u32::from(range.start()) as usize;
            let end = u32::from(range.end()) as usize;
            if start >= body_end {
                continue;
            }
            let relative_start = start.max(body_start) - body_start;
            let relative_end = end.min(body_end) - body_start;
            if relative_start >= relative_end {
                continue;
            }
            if node.kind() == SyntaxKind::Statement
                && let Some(statement) = tpd_syntax::Statement::cast(node)
            {
                let Some(key) = statement.key_token() else {
                    continue;
                };
                let (block, inner) = match statement.block() {
                    Some(block) => {
                        let range = block.syntax().text_range();
                        let inner_start = u32::from(range.start()) as usize;
                        let inner_end = u32::from(range.end()) as usize;
                        let block = (
                            inner_start.max(body_start) - body_start,
                            inner_end.min(body_end) - body_start,
                        );
                        // The parser attaches trivia before `{` to the block node, so its
                        // text only starts with the brace when nothing separates them.
                        let inner = if wrapper.as_bytes().get(inner_start) == Some(&b'{') {
                            let start = inner_start.saturating_add(1).max(body_start);
                            let end = inner_end.saturating_sub(1).min(body_end);
                            (start <= end).then_some((start - body_start, end - body_start))
                        } else {
                            None
                        };
                        (Some(block), inner)
                    }
                    None => (None, None),
                };
                items.push(BodyItem::Statement {
                    key: key.text().to_owned(),
                    start: relative_start,
                    end: relative_end,
                    block,
                    inner,
                });
            } else {
                items.push(BodyItem::Fragment {
                    start: relative_start,
                    end: relative_end,
                });
            }
        } else if let Some(token) = element.into_token()
            && token.kind() == SyntaxKind::Comment
        {
            let range = token.text_range();
            let start = (u32::from(range.start()) as usize).max(body_start) - body_start;
            let end = (u32::from(range.end()) as usize).min(body_end) - body_start;
            if start < end {
                items.push(BodyItem::Fragment { start, end });
            }
        }
    }
    items
}

/// Normalises `//` comments to PDX `#` comments.
pub(crate) fn normalize_comments(body: &str) -> String {
    body.lines()
        .map(|line| {
            if line.trim_start().starts_with("//") {
                line.replacen("//", "#", 1)
            } else {
                line.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Atom value of the first statement with `key`.
pub(crate) fn field_atom(block: &PdxBlock, key: &str) -> Option<Name> {
    let value = block.items().iter().find_map(|item| match item {
        PdxItem::Statement {
            key: item_key,
            value,
        } if item_key == key => Some(value),
        _ => None,
    })?;
    value_atom(value)
}

/// Block value of the first statement with `key`.
pub(crate) fn field_block<'a>(block: &'a PdxBlock, key: &str) -> Option<&'a PdxBlock> {
    match field_value(block, key)? {
        PdxValue::Block(child) => Some(child),
        PdxValue::Atom(_) => None,
    }
}

fn field_value<'a>(block: &'a PdxBlock, key: &str) -> Option<&'a PdxValue> {
    block.items().iter().find_map(|item| match item {
        PdxItem::Statement {
            key: item_key,
            value,
        } if item_key == key => Some(value),
        _ => None,
    })
}

/// True when a statement with `key` exists.
pub(crate) fn has_field(block: &PdxBlock, key: &str) -> bool {
    block
        .items()
        .iter()
        .any(|item| matches!(item, PdxItem::Statement { key: item_key, .. } if item_key == key))
}

/// Statement keys and values in source order.
pub(crate) fn body_statements(block: &PdxBlock) -> impl Iterator<Item = (&str, &PdxValue)> {
    block.items().iter().filter_map(|item| match item {
        PdxItem::Statement { key, value } => Some((key.as_str(), value)),
        _ => None,
    })
}

/// Cleaned atom of a value, when the value is an atom.
pub(crate) fn value_atom(value: &PdxValue) -> Option<Name> {
    match value {
        PdxValue::Atom(atom) => Some(clean_atom(atom)),
        PdxValue::Block(_) => None,
    }
}

/// Cleaned atom text of a CST value.
pub(crate) fn atom_name(value: Value) -> Name {
    clean_atom(&value.text())
}

/// True when the atom is a number.
pub(crate) fn is_number(value: &Name) -> bool {
    value.as_str().parse::<f64>().is_ok()
}

/// True for `yes`/`no`.
pub(crate) fn is_bool_atom(value: &Name) -> bool {
    matches!(value.as_str(), "yes" | "no")
}
