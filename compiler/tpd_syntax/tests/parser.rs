//! Parser structure and error classification.

use tpd_syntax::{AstNode, SourceFile, SyntaxErrorKind, SyntaxKind, parse_cwt, parse_pdx};

fn has_error(parse: &tpd_syntax::Parse, expected: &SyntaxErrorKind) -> bool {
    parse.errors().iter().any(|error| &error.kind == expected)
}

#[test]
fn parses_simple_statements() {
    let parse = parse_pdx(b"namespace = sov\nfocus_tree = { id = soviet_focus }\n");
    assert!(parse.ok(), "{:?}", parse.errors());
    assert_eq!(
        parse.text(),
        "namespace = sov\nfocus_tree = { id = soviet_focus }\n"
    );
}

#[test]
fn pdx_closes_blocks_at_eof_like_the_engine() {
    let text = "focus_tree = {\n  id = x\n";
    let parse = parse_pdx(text.as_bytes());
    assert!(parse.ok(), "{:?}", parse.errors());
    assert_eq!(parse.text(), text);
}

#[test]
fn cwt_reports_unclosed_block() {
    let parse = parse_cwt(b"types = {\n  type[focus] = {\n    path = x\n");
    assert!(!parse.ok());
    assert!(has_error(&parse, &SyntaxErrorKind::UnterminatedBlock));
}

#[test]
fn reports_stray_brace_between_statements() {
    let parse = parse_pdx(b"}\na = b\n");
    assert!(!parse.ok());
    assert!(has_error(
        &parse,
        &SyntaxErrorKind::UnexpectedToken {
            found: SyntaxKind::RBrace
        }
    ));
    assert_eq!(parse.text(), "}\na = b\n");
}

#[test]
fn ignores_trailing_stray_braces() {
    // Shipped script relies on the engine ignoring closing braces that close nothing at
    // the end of the file.
    let parse = parse_pdx(b"a = b\n}\n\n}\n");
    assert!(parse.ok(), "{:?}", parse.errors());
    assert_eq!(parse.text(), "a = b\n}\n\n}\n");
}

#[test]
fn reports_missing_value() {
    let parse = parse_pdx(b"key = = value\n");
    assert!(has_error(
        &parse,
        &SyntaxErrorKind::ExpectedValue {
            found: Some(SyntaxKind::Eq)
        }
    ));
}

#[test]
fn missing_value_before_closer_does_not_cascade() {
    // Shipped `particle_repository.txt` ends a block with a value-less `force =`.
    let parse = parse_pdx(b"root = {\n  force =\n}\nnext = yes\n");
    assert_eq!(parse.errors().len(), 1, "{:?}", parse.errors());
    assert!(has_error(
        &parse,
        &SyntaxErrorKind::ExpectedValue {
            found: Some(SyntaxKind::RBrace)
        }
    ));
    let file = SourceFile::cast(parse.syntax()).expect("source file");
    let keys: Vec<String> = file
        .statements()
        .filter_map(|statement| statement.key_token())
        .map(|token| token.text().to_owned())
        .collect();
    assert_eq!(keys, vec!["root", "next"]);
}

#[test]
fn deep_nesting_does_not_overflow() {
    let mut text = String::from("a = ");
    text.push_str(&"{".repeat(10_000));
    text.push_str(&"}".repeat(10_000));
    let parse = parse_pdx(text.as_bytes());
    assert!(has_error(&parse, &SyntaxErrorKind::RecursionLimit));
    assert_eq!(parse.text(), text);
}

#[test]
fn cwt_parses_type_blocks() {
    let text = "types = {\n  type[focus] = {\n    path = \"game/common/national_focus\"\n    name_field = \"id\"\n  }\n}\n";
    let parse = parse_cwt(text.as_bytes());
    assert!(parse.ok(), "{:?}", parse.errors());
    assert_eq!(parse.text(), text);
}

#[test]
fn bare_value_sequences() {
    let parse = parse_pdx(b"traits = { 1 2 3 }\nrandom_list = { 10 = { a = b } }\n");
    assert!(parse.ok(), "{:?}", parse.errors());
}

#[test]
fn malformed_input_always_terminates() {
    for input in [
        b"= = =".as_slice(),
        b"a = { b = { c = } }",
        b"\"unterminated",
        b"a ! b",
        b"@@@",
        b"{}{}{}",
        b"a = [x]",
    ] {
        let parse = parse_pdx(input);
        let _ = parse.text();
    }
}

#[test]
fn parse_reports_encoding_and_line_index() {
    let parse = parse_pdx(b"a = b\n");
    assert_eq!(parse.encoding(), tpd_syntax::Encoding::Utf8);
    let position = parse.line_index().line_column(6);
    assert_eq!(position.line, 2);
    assert_eq!(position.column, 1);
}
