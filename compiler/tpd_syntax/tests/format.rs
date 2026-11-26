//! Canonical formatting: normalization, idempotence, styles and comments.

use tpd_syntax::{AstNode, FormatStyle, Formatter, SourceFile, parse_pdx};

fn format_text(text: &str, style: FormatStyle) -> String {
    let parse = parse_pdx(text.as_bytes());
    assert!(parse.errors().is_empty(), "{:?}", parse.errors());
    let source = SourceFile::cast(parse.syntax()).expect("source file");
    Formatter::new(style).format(&source)
}

#[test]
fn normalizes_spacing_and_keeps_comments() {
    let text = "# leading comment\n\nidea = {   color   =  red  # inline\n\t\tmodifier = {   political_power_cost = 0.25 } }";
    let formatted = format_text(text, FormatStyle::Tabs);
    assert_eq!(
        formatted,
        "# leading comment\n\nidea = {\n\tcolor = red\n\t# inline\n\tmodifier = {\n\t\tpolitical_power_cost = 0.25\n\t}\n}\n"
    );
    let again = format_text(&formatted, FormatStyle::Tabs);
    assert_eq!(formatted, again);
}

#[test]
fn indents_nested_blocks_with_spaces() {
    let text = "a = { b = { c = 1 } }";
    assert_eq!(
        format_text(text, FormatStyle::Spaces2),
        "a = {\n  b = {\n    c = 1\n  }\n}\n"
    );
}

#[test]
fn empty_blocks_are_compact() {
    assert_eq!(
        format_text("empty = { }", FormatStyle::Tabs),
        "empty = { }\n"
    );
}

#[test]
fn preserves_operators_and_quotes() {
    let text = "flag = yes\nwar_support > 0.3\nname = \"quoted string\"";
    assert_eq!(
        format_text(text, FormatStyle::Tabs),
        "flag = yes\nwar_support > 0.3\nname = \"quoted string\"\n"
    );
}

#[test]
fn four_space_style() {
    assert_eq!(
        format_text("a = { b = 1 }", FormatStyle::Spaces4),
        "a = {\n    b = 1\n}\n"
    );
}

#[test]
fn blank_lines_are_preserved_at_most_once() {
    let text = "a = 1\n\n\n\nb = 2\n";
    assert_eq!(format_text(text, FormatStyle::Tabs), "a = 1\n\nb = 2\n");
}
