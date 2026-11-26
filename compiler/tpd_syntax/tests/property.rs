//! Property tests for the parser's core guarantees.

use proptest::prelude::*;
use tpd_syntax::{LexMode, SourceText, lex, parse_cwt, parse_pdx, print_verbatim};

proptest! {
    #[test]
    fn any_utf8_text_roundtrips(text in "\\PC{0,512}") {
        let bytes = text.as_bytes();
        let parse = parse_pdx(bytes);
        prop_assert_eq!(parse.text(), text.as_str());
        prop_assert_eq!(print_verbatim(&parse), bytes.to_vec());
    }

    #[test]
    fn arbitrary_bytes_roundtrip(data in proptest::collection::vec(any::<u8>(), 0..2048)) {
        let parse = parse_pdx(&data);
        prop_assert_eq!(print_verbatim(&parse), data);
    }

    #[test]
    fn arbitrary_bytes_do_not_panic_and_cover_input(data in proptest::collection::vec(any::<u8>(), 0..4096)) {
        let parse = parse_cwt(&data);
        let decoded = SourceText::decode(&data);
        prop_assert_eq!(parse.text(), decoded.text());
        let token_bytes: usize = lex(parse.text(), LexMode::Cwt)
            .tokens
            .iter()
            .map(|token| token.span.len() as usize)
            .sum();
        prop_assert_eq!(token_bytes, parse.text().len());
    }

    #[test]
    fn pdx_and_cwt_never_disagree_about_roundtrip(data in proptest::collection::vec(any::<u8>(), 0..512)) {
        prop_assert_eq!(print_verbatim(&parse_pdx(&data)), data.clone());
        prop_assert_eq!(print_verbatim(&parse_cwt(&data)), data);
    }
}
