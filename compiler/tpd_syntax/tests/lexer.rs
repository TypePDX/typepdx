//! Lexer behaviour and byte coverage.

use tpd_syntax::{LexMode, SyntaxKind, lex};

fn kinds(text: &str, mode: LexMode) -> Vec<SyntaxKind> {
    lex(text, mode)
        .tokens
        .into_iter()
        .map(|token| token.kind)
        .collect()
}

fn cover(text: &str, mode: LexMode) {
    let lexed = lex(text, mode);
    let mut offset = 0_usize;
    for token in &lexed.tokens {
        assert_eq!(
            token.span.start() as usize,
            offset,
            "gap or overlap in {text:?}"
        );
        offset = token.span.end() as usize;
    }
    assert_eq!(offset, text.len(), "uncovered bytes in {text:?}");
}

#[test]
fn statement_tokens() {
    assert_eq!(
        kinds("namespace = sov\n", LexMode::Pdx),
        vec![
            SyntaxKind::Word,
            SyntaxKind::Whitespace,
            SyntaxKind::Eq,
            SyntaxKind::Whitespace,
            SyntaxKind::Word,
            SyntaxKind::Whitespace,
        ]
    );
}

#[test]
fn bom_and_comments() {
    assert_eq!(
        kinds("\u{feff}#!gfx:x\n", LexMode::Pdx),
        vec![SyntaxKind::Bom, SyntaxKind::Comment, SyntaxKind::Whitespace,]
    );
    cover("\u{feff}#!gfx:x\r\n", LexMode::Pdx);
}

#[test]
fn strings_and_escapes() {
    let text = r#"a = "b c # not comment" b = "q\"x" c = "unterminated"#;
    let lexed = lex(text, LexMode::Pdx);
    assert_eq!(lexed.errors.len(), 1);
    assert!(
        lexed
            .tokens
            .iter()
            .any(|token| token.kind == SyntaxKind::String)
    );
    cover(text, LexMode::Pdx);
}

#[test]
fn operators() {
    let kinds = kinds("a <= b >= c != d <> e ?= f == g < h > i", LexMode::Pdx);
    let operators: Vec<SyntaxKind> = kinds
        .into_iter()
        .filter(|kind| kind.is_operator())
        .collect();
    assert_eq!(
        operators,
        vec![
            SyntaxKind::Le,
            SyntaxKind::Ge,
            SyntaxKind::Neq,
            SyntaxKind::Neq,
            SyntaxKind::Qeq,
            SyntaxKind::Eq2,
            SyntaxKind::Lt,
            SyntaxKind::Gt,
        ]
    );
}

#[test]
fn cwt_brackets_and_angle_refs() {
    let text = "alias[effect:add_ideas] = <idea>\ntype[focus] = {\n  name_field = \"id\"\n}\n";
    let lexed = lex(text, LexMode::Cwt);
    assert!(lexed.errors.is_empty());
    cover(text, LexMode::Cwt);
    assert!(
        lexed
            .tokens
            .iter()
            .any(|token| token.kind == SyntaxKind::BracketedId)
    );
    assert!(
        lexed
            .tokens
            .iter()
            .any(|token| token.kind == SyntaxKind::AngleRef)
    );
}

#[test]
fn cwt_union_pipes_are_tokens() {
    let text = "alias[effect:x] = idea|value[variable]";
    let lexed = lex(text, LexMode::Cwt);
    assert_eq!(
        lexed
            .tokens
            .iter()
            .filter(|token| token.kind == SyntaxKind::Pipe)
            .count(),
        1
    );
}

#[test]
fn unterminated_bracket_is_reported() {
    let lexed = lex("alias[effect:x", LexMode::Cwt);
    assert_eq!(lexed.errors.len(), 1);
    cover("alias[effect:x", LexMode::Cwt);
}

#[test]
fn words_keep_dates_paths_and_vars() {
    let text = "@var = 1936.1.1 gfx/a.dds var:name -0.5 50%";
    let lexed = lex(text, LexMode::Pdx);
    assert!(lexed.errors.is_empty());
    cover(text, LexMode::Pdx);
}

#[test]
fn arbitrary_bytes_cover_the_input() {
    let bytes: Vec<u8> = (0_u8..=255).collect();
    let text: String = bytes.iter().map(|byte| char::from(*byte)).collect();
    cover(&text, LexMode::Pdx);
    cover(&text, LexMode::Cwt);
}
