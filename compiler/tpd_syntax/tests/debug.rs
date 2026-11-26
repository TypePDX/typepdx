//! Debug tree rendering for `parse --tree`.

use tpd_syntax::{debug_tree, parse_pdx};

#[test]
fn debug_tree_contains_kinds_and_text() {
    let parse = parse_pdx(b"a = b # c\n");
    let tree = debug_tree(&parse.syntax());
    assert!(tree.contains("SourceFile"));
    assert!(tree.contains("Statement"));
    assert!(tree.contains("Comment"));
    assert!(tree.contains("# c"));
}

#[test]
fn debug_tree_is_indented() {
    let parse = parse_pdx(b"a = { b = 1 }\n");
    let tree = debug_tree(&parse.syntax());
    let lines: Vec<&str> = tree.lines().collect();
    assert!(
        lines
            .first()
            .is_some_and(|line| line.starts_with("SourceFile"))
    );
    assert!(lines.iter().any(|line| line.starts_with("  Statement")));
    assert!(lines.iter().any(|line| line.starts_with("    Word")));
}
