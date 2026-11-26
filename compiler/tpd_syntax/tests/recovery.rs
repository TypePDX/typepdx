//! Error recovery: malformed input yields diagnostics, never a panic, and still covers
//! every input byte.

use tpd_syntax::{AstNode, SourceFile, SyntaxErrorKind, parse_cwt, parse_pdx};

fn assert_recovers(parse: &tpd_syntax::Parse, input: &[u8]) {
    assert_eq!(
        parse.text(),
        tpd_syntax::SourceText::decode(input).text(),
        "CST does not cover the whole input"
    );
    assert!(
        !parse.errors().is_empty(),
        "malformed input produced no errors"
    );
}

#[test]
fn pdx_unclosed_blocks_are_closed_at_eof() {
    // The engine closes open blocks at the end of input, and shipped game files rely on
    // it: no diagnostic, but the tree must still cover every byte.
    let input = b"focus_tree = {\n  focus = {\n    id = x\n";
    let parse = parse_pdx(input);
    assert!(parse.ok(), "{:?}", parse.errors());
    assert_eq!(parse.text(), "focus_tree = {\n  focus = {\n    id = x\n");
    assert!(SourceFile::cast(parse.syntax()).is_some_and(|file| file.statements().count() == 1));
}

#[test]
fn cwt_unclosed_blocks_report_errors() {
    let input = b"types = {\n  type[focus] = {\n    path = x\n";
    let parse = parse_cwt(input);
    assert_recovers(&parse, input);
    assert!(
        parse
            .errors()
            .iter()
            .any(|error| error.kind == SyntaxErrorKind::UnterminatedBlock)
    );
}

#[test]
fn stray_tokens_report_errors() {
    for input in [b"}\na = b\n" as &[u8], b"a = = b", b"\"unterminated"] {
        let parse = parse_pdx(input);
        assert_recovers(&parse, input);
        let _ = tpd_syntax::debug_tree(&parse.syntax());
    }
}

#[test]
fn trailing_stray_braces_are_ignored() {
    let input = b"a = b\n}\n}\n";
    let parse = parse_pdx(input);
    assert!(parse.ok(), "{:?}", parse.errors());
    assert_eq!(parse.text(), "a = b\n}\n}\n");
}

#[test]
fn cwt_recovery() {
    let input = b"alias[effect:x = { a = b\n";
    let parse = parse_cwt(input);
    assert!(!parse.errors().is_empty());
    assert_recovers(&parse, input);
}

#[test]
fn recursion_limit_is_reported_without_overflow() {
    let mut input = String::from("a = ");
    input.push_str(&"{".repeat(4096));
    input.push_str(&"}".repeat(4096));
    let parse = parse_pdx(input.as_bytes());
    assert!(
        parse
            .errors()
            .iter()
            .any(|error| error.kind == SyntaxErrorKind::RecursionLimit)
    );
    assert_eq!(parse.text(), input);
}

#[test]
fn empty_and_comment_only_inputs_are_fine() {
    for input in [b"".as_slice(), b"# only a comment\n", b"   \n\t"] {
        assert!(
            parse_pdx(input).errors().is_empty(),
            "{:?}",
            parse_pdx(input).errors()
        );
    }
}
