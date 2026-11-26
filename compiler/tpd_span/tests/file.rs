//! File handle behaviour.

use tpd_span::{FileId, FileSpan, Span};

#[test]
fn file_ids_order_by_index() {
    let first = FileId::new(1);
    let second = FileId::new(2);
    assert!(first < second);
    assert_eq!(first.index(), 1);
}

#[test]
fn file_span_keeps_file_and_range() {
    let span = FileSpan::new(FileId::new(3), Span::new(10, 20));
    assert_eq!(span.file.index(), 3);
    assert_eq!(span.start(), 10);
    assert_eq!(span.end(), 20);
    assert_eq!(span.span(), Span::new(10, 20));
    assert_eq!(span.with_span(Span::empty(4)).start(), 4);
}

#[test]
fn empty_file_span_is_zero_length() {
    let span = FileSpan::empty(FileId::new(7), 42);
    assert_eq!(span.file.index(), 7);
    assert_eq!(span.start(), 42);
    assert_eq!(span.end(), 42);
    assert!(span.span().is_empty());
}
