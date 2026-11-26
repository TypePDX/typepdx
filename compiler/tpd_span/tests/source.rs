//! Source decoding and byte-exact reproduction.

use tpd_span::{Encoding, SourceText};

#[test]
fn utf8_roundtrips_exactly() {
    let bytes = "# comment\r\nkey = \"value\"\n".as_bytes();
    let source = SourceText::decode(bytes);
    assert_eq!(source.encoding(), Encoding::Utf8);
    assert_eq!(source.text(), "# comment\r\nkey = \"value\"\n");
    assert_eq!(source.to_bytes(), bytes);
    assert!(source.matches_bytes(bytes));
}

#[test]
fn bom_is_part_of_the_text() {
    let bytes = b"\xef\xbb\xbfkey = value\n";
    let source = SourceText::decode(bytes);
    assert!(source.text().starts_with('\u{feff}'));
    assert_eq!(source.to_bytes(), bytes);
}

#[test]
fn latin1_preserves_arbitrary_bytes() {
    let bytes = [0x00_u8, 0xff, 0x80, b'a', 0xc3];
    let source = SourceText::decode(&bytes);
    assert_eq!(source.encoding(), Encoding::Latin1);
    assert_eq!(source.text().chars().count(), bytes.len());
    assert_eq!(source.to_bytes(), bytes);
    assert!(source.matches_bytes(&bytes));
}

#[test]
fn every_single_byte_roundtrips() {
    for byte in 0u8..=255 {
        let source = SourceText::decode(&[byte]);
        assert_eq!(source.to_bytes(), [byte], "byte {byte}");
    }
}

#[test]
fn empty_input() {
    let source = SourceText::decode(b"");
    assert!(source.is_empty());
    assert_eq!(source.span().len(), 0);
    assert_eq!(source.to_bytes(), b"");
}

#[test]
fn slice_uses_byte_spans() {
    let source = SourceText::decode("abc\ndef".as_bytes());
    assert_eq!(source.slice(tpd_span::Span::new(0, 3)), Some("abc"));
    assert_eq!(source.slice(tpd_span::Span::new(4, 7)), Some("def"));
    assert_eq!(source.slice(tpd_span::Span::new(0, 99)), None);
}

#[test]
fn from_rust_strings_is_utf8() {
    let source = SourceText::from_utf8(String::from("x"));
    assert_eq!(source.encoding(), Encoding::Utf8);
    assert_eq!(source.to_bytes(), b"x");
}
