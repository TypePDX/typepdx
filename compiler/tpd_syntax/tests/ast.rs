//! Typed AST navigation over the lossless tree.

use tpd_syntax::{AstNode, Block, SourceFile, Statement, Value, parse_cwt, parse_pdx};

#[test]
fn navigates_statements() {
    let parse = parse_pdx(b"focus_tree = {\n  id = soviet_focus\n}\nnamespace = sov\n");
    let file = SourceFile::cast(parse.syntax()).expect("source file");
    let keys: Vec<String> = file
        .statements()
        .filter_map(|statement| statement.key_token())
        .map(|token| token.text().to_owned())
        .collect();
    assert_eq!(keys, vec!["focus_tree", "namespace"]);
}

#[test]
fn blocks_expose_statements_and_elements() {
    let parse = parse_pdx(b"ideas = { country = { a = 1 b = 2 } }");
    let file = SourceFile::cast(parse.syntax()).expect("source file");
    let tree = file.statements().next().expect("statement");
    let ideas = tree.block().expect("block");
    assert_eq!(ideas.statements().count(), 1);
    let country = ideas
        .statements()
        .next()
        .expect("country")
        .block()
        .expect("block");
    assert_eq!(country.statements().count(), 2);
    assert_eq!(ideas.elements().count(), 1);
}

#[test]
fn statement_accessors() {
    let parse = parse_pdx(b"add_ideas = { one two } # comment\n");
    let file = SourceFile::cast(parse.syntax()).expect("source file");
    let statement = file.statements().next().expect("statement");
    assert!(statement.key_is("add_ideas"));
    assert!(!statement.key_is("remove_ideas"));
    assert_eq!(
        statement
            .operator_token()
            .map(|token| token.text().to_owned()),
        Some("=".to_owned())
    );
    assert!(statement.has_block());
    assert!(statement.block().is_some());
    assert!(statement.value().is_none());
}

#[test]
fn value_text_concatenates_union() {
    let parse = parse_cwt(b"alias[effect:x] = idea|value[variable]\n");
    let file = SourceFile::cast(parse.syntax()).expect("source file");
    let statement = file.statements().next().expect("statement");
    let value: Value = statement.value().expect("value");
    assert_eq!(value.text(), "idea|value[variable]");
    assert_eq!(
        value.atom_token().map(|token| token.text().to_owned()),
        Some("idea".to_owned())
    );
}

#[test]
fn block_casts_roundtrip() {
    let parse = parse_pdx(b"outer = { inner = { a = b } }");
    let file = SourceFile::cast(parse.syntax()).expect("source file");
    let outer: Block = file
        .statements()
        .next()
        .expect("outer")
        .block()
        .expect("outer block");
    let statement: Statement = outer.statements().next().expect("inner");
    assert!(statement.key_is("inner"));
    let block = statement.block().expect("inner block");
    assert_eq!(block.statements().count(), 1);
}
