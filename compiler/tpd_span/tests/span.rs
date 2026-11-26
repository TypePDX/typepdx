//! Span arithmetic and range conversion.

use tpd_span::Span;

#[test]
fn new_and_accessors() {
    let span = Span::new(3, 11);
    assert_eq!(span.start(), 3);
    assert_eq!(span.end(), 11);
    assert_eq!(span.len(), 8);
    assert!(!span.is_empty());
}

#[test]
fn empty_span_contains_nothing() {
    let span = Span::empty(7);
    assert!(span.is_empty());
    assert_eq!(span.start(), 7);
    assert_eq!(span.end(), 7);
    assert!(!span.contains(7));
}

#[test]
fn contains_and_overlaps() {
    let span = Span::new(10, 20);
    assert!(span.contains(10));
    assert!(span.contains(19));
    assert!(!span.contains(20));
    assert!(!span.contains(9));
    assert!(span.contains_span(Span::new(12, 14)));
    assert!(!span.contains_span(Span::new(19, 21)));
    assert!(span.overlaps(Span::new(19, 25)));
    assert!(!span.overlaps(Span::new(20, 25)));
}

#[test]
fn union_covers_both() {
    let left = Span::new(4, 8);
    let right = Span::new(1, 6);
    let union = left.union(right);
    assert_eq!(union, Span::new(1, 8));
    assert_eq!(left.union(left), left);
}

#[test]
fn range_conversions_roundtrip() {
    let span = Span::new(2, 9);
    assert_eq!(span.to_range(), 2..9);
    assert_eq!(span.to_usize_range(), 2..9);
    let from_range = Span::from(5..13usize);
    assert_eq!(from_range, Span::new(5, 13));
    let as_range: std::ops::Range<usize> = span.into();
    assert_eq!(as_range, 2..9);
}
