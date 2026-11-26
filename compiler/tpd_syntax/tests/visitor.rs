//! Tree visitor traversal.

use tpd_syntax::{
    AstNode, SourceFile, SyntaxKind, SyntaxNode, SyntaxToken, Visitor, parse_pdx, walk,
};

#[derive(Default)]
struct Counter {
    nodes: usize,
    tokens: usize,
    statements: usize,
    deepest: usize,
    depth: usize,
    comments: usize,
}

impl Visitor for Counter {
    fn enter_node(&mut self, node: &SyntaxNode) {
        self.nodes += 1;
        self.depth += 1;
        self.deepest = self.deepest.max(self.depth);
        if node.kind() == SyntaxKind::Statement {
            self.statements += 1;
        }
    }

    fn leave_node(&mut self, _node: &SyntaxNode) {
        self.depth = self.depth.saturating_sub(1);
    }

    fn token(&mut self, token: &SyntaxToken) {
        self.tokens += 1;
        if token.kind() == SyntaxKind::Comment {
            self.comments += 1;
        }
    }
}

#[test]
fn walks_the_whole_tree() {
    let parse = parse_pdx(b"a = { b = 1 c = { d = 2 } } # tail\n");
    let root = parse.syntax();
    let mut counter = Counter::default();
    walk(&root, &mut counter);
    assert_eq!(counter.statements, 4);
    assert_eq!(counter.comments, 1);
    assert!(counter.nodes >= 5);
    assert!(counter.deepest >= 3);

    let total_tokens = root
        .descendants_with_tokens()
        .filter_map(|element| element.into_token())
        .count();
    assert_eq!(counter.tokens, total_tokens);
    assert_eq!(counter.depth, 0);
}

#[test]
fn typed_root_can_be_walked() {
    let parse = parse_pdx(b"focus_tree = { id = x }\n");
    let file = SourceFile::cast(parse.syntax()).expect("source file");
    let mut counter = Counter::default();
    walk(file.syntax(), &mut counter);
    assert_eq!(counter.statements, 2);
}
