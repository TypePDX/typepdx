//! Small helpers shared by the analyses.

use tpd_span::Span;
use tpd_syntax::{Block, SyntaxNode};

/// Byte span of a syntax node.
pub(crate) fn text_span(node: &SyntaxNode) -> Span {
    let range = node.text_range();
    Span::new(
        u32::from(range.start()) as usize,
        u32::from(range.end()) as usize,
    )
}

/// First atom value of a field inside a block.
pub(crate) fn field_atom(block: &Block, key: &str) -> Option<tpd_span::Name> {
    block
        .statements()
        .find(|statement| statement.key_is(key))
        .and_then(|statement| statement.value())
        .map(|value| tpd_hir::clean_atom(&value.text()))
        .filter(|value| !value.is_empty())
}
