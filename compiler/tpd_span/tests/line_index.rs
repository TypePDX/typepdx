//! Byte offset to line/column mapping.

use tpd_span::{LineColumn, LineIndex};

#[test]
fn maps_offsets_on_lf_text() {
    let index = LineIndex::new("abc\ndef\n");
    assert_eq!(index.line_column(0), LineColumn { line: 1, column: 1 });
    assert_eq!(index.line_column(2), LineColumn { line: 1, column: 3 });
    assert_eq!(index.line_column(4), LineColumn { line: 2, column: 1 });
    assert_eq!(index.line_column(8), LineColumn { line: 3, column: 1 });
    assert_eq!(index.line_count(), 3);
}

#[test]
fn handles_crlf_as_newline() {
    let index = LineIndex::new("abc\r\ndef");
    assert_eq!(index.line_column(5), LineColumn { line: 2, column: 1 });
    assert_eq!(index.line_count(), 2);
}

#[test]
fn unterminated_line_is_counted() {
    let index = LineIndex::new("a\nb");
    assert_eq!(index.line_count(), 2);
    assert_eq!(index.line_column(2), LineColumn { line: 2, column: 1 });
}

#[test]
fn line_starts_are_one_based() {
    let index = LineIndex::new("a\nbb\nccc");
    assert_eq!(index.line_start(1), Some(0));
    assert_eq!(index.line_start(2), Some(2));
    assert_eq!(index.line_start(3), Some(5));
    assert_eq!(index.line_start(0), None);
    assert_eq!(index.line_start(4), None);
}

#[test]
fn empty_text_has_one_line() {
    let index = LineIndex::new("");
    assert_eq!(index.line_count(), 1);
    assert_eq!(index.line_column(0), LineColumn { line: 1, column: 1 });
}
