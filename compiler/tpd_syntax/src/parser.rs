//! Recursive-descent parser with error recovery for PDX script and CWT config.
//!
//! The parser emits a flat event stream (start node, token, finish node) that is later
//! materialised into a rowan `GreenNode`. Keeping the parser independent of tree-builder
//! lifetimes makes the recovery logic straightforward: every loop either consumes input or
//! is force-advanced, so arbitrary bytes cannot make the parser hang.
//!
//! Grammar (both modes; CWT adds bracket keys, angle references and `|` unions):
//!
//! ```text
//! source_file := element*
//! element     := block | statement | value
//! block       := '{' element* '}'
//! statement   := key operator value
//! value       := atom ('|' atom)*
//! atom        := WORD | STRING | BRACKETED_ID | ANGLE_REF | block
//! ```

use rowan::{GreenNode, GreenNodeBuilder, TextRange, TextSize};
use tpd_span::{Encoding, LineIndex, SourceText, Span};

use crate::error::{SyntaxError, SyntaxErrorKind};
use crate::lexer::{LexMode, Token, lex};
use crate::syntax_kind::{Lang, SyntaxKind, SyntaxNode};

/// Hard limit for nested blocks.
///
/// Deeper input is flattened into a recovered region instead of recursing further, so
/// hostile input cannot overflow the stack.
const MAX_NESTING: usize = 128;

/// A parsed file: the lossless tree, its source text and syntax errors.
#[derive(Clone, Debug)]
pub struct Parse {
    source: SourceText,
    green: GreenNode,
    errors: Vec<SyntaxError>,
}

impl Parse {
    /// Red-tree root for navigation.
    #[must_use]
    pub fn syntax(&self) -> SyntaxNode {
        SyntaxNode::new_root(self.green.clone())
    }

    /// Decoded source text.
    #[must_use]
    pub fn source(&self) -> &SourceText {
        &self.source
    }

    /// Decoded text.
    #[must_use]
    pub fn text(&self) -> &str {
        self.source.text()
    }

    /// Encoding used to decode the input.
    #[must_use]
    pub const fn encoding(&self) -> Encoding {
        self.source.encoding()
    }

    /// Syntax errors in source order, lexer errors first.
    #[must_use]
    pub fn errors(&self) -> &[SyntaxError] {
        &self.errors
    }

    /// True when the file parsed without syntax errors.
    #[must_use]
    pub fn ok(&self) -> bool {
        self.errors.is_empty()
    }

    /// Reproduces the input bytes exactly.
    #[must_use]
    pub fn to_bytes(&self) -> Vec<u8> {
        self.source.to_bytes()
    }

    /// Line index for rendering diagnostics against this file.
    #[must_use]
    pub fn line_index(&self) -> LineIndex {
        self.source.line_index()
    }
}

/// Parses PDX script bytes.
#[must_use]
pub fn parse_pdx(bytes: &[u8]) -> Parse {
    parse(bytes, LexMode::Pdx)
}

/// Parses CWT config bytes.
#[must_use]
pub fn parse_cwt(bytes: &[u8]) -> Parse {
    parse(bytes, LexMode::Cwt)
}

fn parse(bytes: &[u8], mode: LexMode) -> Parse {
    let source = SourceText::decode(bytes);
    let lexed = lex(source.text(), mode);
    let mut parser = Parser::new(source.text(), &lexed.tokens);
    parser.source_file();
    let green = build_tree(source.text(), &parser.events);
    let mut errors = lexed.errors;
    errors.extend(parser.errors);
    Parse {
        source,
        green,
        errors,
    }
}

enum Event {
    Start(SyntaxKind),
    Finish,
    Token(SyntaxKind, TextRange),
}

fn text_range(span: Span) -> TextRange {
    TextRange::new(TextSize::from(span.start()), TextSize::from(span.end()))
}

fn build_tree(text: &str, events: &[Event]) -> GreenNode {
    let mut builder = GreenNodeBuilder::new();
    for event in events {
        match event {
            Event::Start(kind) => builder.start_node(<Lang as rowan::Language>::kind_to_raw(*kind)),
            Event::Finish => builder.finish_node(),
            Event::Token(kind, range) => {
                let start = u32::from(range.start()) as usize;
                let end = u32::from(range.end()) as usize;
                let token_text = text.get(start..end).unwrap_or_default();
                builder.token(<Lang as rowan::Language>::kind_to_raw(*kind), token_text);
            }
        }
    }
    builder.finish()
}

struct Parser<'a> {
    text: &'a str,
    tokens: &'a [Token],
    pos: usize,
    events: Vec<Event>,
    errors: Vec<SyntaxError>,
    depth: usize,
}

impl<'a> Parser<'a> {
    fn new(text: &'a str, tokens: &'a [Token]) -> Self {
        Self {
            text,
            tokens,
            pos: 0,
            events: Vec::with_capacity(tokens.len() + 16),
            errors: Vec::new(),
            depth: 0,
        }
    }

    fn start(&mut self, kind: SyntaxKind) {
        self.events.push(Event::Start(kind));
    }

    fn finish(&mut self) {
        // Leading trivia is deliberately not consumed here: it stays attached to the
        // following node, which is required for CWT annotations (`## scope = ...`) and
        // keeps round-tripping trivially byte-exact.
        self.events.push(Event::Finish);
    }

    fn eat_trivia(&mut self) {
        while let Some(token) = self.tokens.get(self.pos) {
            if !token.kind.is_trivia() {
                break;
            }
            self.events
                .push(Event::Token(token.kind, text_range(token.span)));
            self.pos = self.pos.saturating_add(1);
        }
    }

    fn bump(&mut self) {
        self.eat_trivia();
        if let Some(token) = self.tokens.get(self.pos) {
            self.events
                .push(Event::Token(token.kind, text_range(token.span)));
            self.pos = self.pos.saturating_add(1);
        }
    }

    fn current(&self) -> Option<SyntaxKind> {
        self.tokens
            .get(self.pos..)
            .unwrap_or_default()
            .iter()
            .find(|token| !token.kind.is_trivia())
            .map(|token| token.kind)
    }

    fn nth(&self, n: usize) -> Option<SyntaxKind> {
        self.tokens
            .get(self.pos..)
            .unwrap_or_default()
            .iter()
            .filter(|token| !token.kind.is_trivia())
            .nth(n)
            .map(|token| token.kind)
    }

    fn at(&self, kind: SyntaxKind) -> bool {
        self.current() == Some(kind)
    }

    fn at_eof(&self) -> bool {
        self.current().is_none()
    }

    fn current_span(&self) -> Span {
        self.tokens
            .get(self.pos..)
            .unwrap_or_default()
            .iter()
            .find(|token| !token.kind.is_trivia())
            .map_or_else(
                || Span::empty(u32::try_from(self.text.len()).unwrap_or(u32::MAX)),
                |token| token.span,
            )
    }

    fn error(&mut self, kind: SyntaxErrorKind) {
        let span = self.current_span();
        self.errors.push(SyntaxError::new(span, kind));
    }

    /// Wraps the current token in an `ERROR` node and consumes it.
    fn error_and_bump(&mut self, kind: SyntaxErrorKind) {
        if self.at_eof() {
            self.error(kind);
            return;
        }
        self.start(SyntaxKind::Error);
        self.error(kind);
        self.bump();
        self.finish();
    }

    // Grammar

    fn source_file(&mut self) {
        self.start(SyntaxKind::SourceFile);
        while !self.at_eof() {
            let before = self.pos;
            self.element();
            if self.pos == before {
                let found = self.current().unwrap_or(SyntaxKind::ErrorToken);
                self.error_and_bump(SyntaxErrorKind::UnexpectedToken { found });
            }
        }
        self.eat_trivia();
        self.finish();
    }

    fn element(&mut self) {
        match self.current() {
            None => {}
            Some(SyntaxKind::LBrace) => self.block(),
            Some(SyntaxKind::RBrace) => {
                self.error_and_bump(SyntaxErrorKind::UnexpectedToken {
                    found: SyntaxKind::RBrace,
                });
            }
            Some(kind)
                if kind.is_key_start() && self.nth(1).is_some_and(SyntaxKind::is_operator) =>
            {
                self.statement();
            }
            Some(kind) if kind.is_atom() => self.value(),
            Some(kind) => self.error_and_bump(SyntaxErrorKind::UnexpectedToken { found: kind }),
        }
    }

    fn statement(&mut self) {
        self.start(SyntaxKind::Statement);
        self.bump();
        if self.current().is_some_and(SyntaxKind::is_operator) {
            self.bump();
        } else {
            let found = self.current();
            self.error_and_bump(SyntaxErrorKind::ExpectedOperator { found });
        }
        match self.current() {
            Some(SyntaxKind::LBrace) => self.block(),
            Some(kind) if kind.is_atom() => self.value(),
            other => self.error_and_bump(SyntaxErrorKind::ExpectedValue { found: other }),
        }
        self.finish();
    }

    fn value(&mut self) {
        self.start(SyntaxKind::Value);
        self.bump();
        loop {
            if !self.at(SyntaxKind::Pipe) {
                break;
            }
            self.bump();
            match self.current() {
                Some(SyntaxKind::LBrace) => self.block(),
                Some(kind) if kind.is_atom() => self.bump(),
                other => {
                    self.error(SyntaxErrorKind::ExpectedValue { found: other });
                    break;
                }
            }
        }
        self.finish();
    }

    fn block(&mut self) {
        if self.depth >= MAX_NESTING {
            self.recover_block();
            return;
        }
        self.start(SyntaxKind::Block);
        self.depth = self.depth.saturating_add(1);
        self.bump();
        loop {
            match self.current() {
                None => {
                    self.error(SyntaxErrorKind::UnterminatedBlock);
                    break;
                }
                Some(SyntaxKind::RBrace) => {
                    self.bump();
                    break;
                }
                _ => {
                    let before = self.pos;
                    self.element();
                    if self.pos == before {
                        let found = self.current().unwrap_or(SyntaxKind::ErrorToken);
                        self.error_and_bump(SyntaxErrorKind::UnexpectedToken { found });
                    }
                }
            }
        }
        self.depth = self.depth.saturating_sub(1);
        self.finish();
    }

    /// Consumes an over-nested block without recursing into it.
    fn recover_block(&mut self) {
        self.start(SyntaxKind::Error);
        self.error(SyntaxErrorKind::RecursionLimit);
        let mut depth: usize = 0;
        if self.at(SyntaxKind::LBrace) {
            self.bump();
            depth = 1;
        }
        while !self.at_eof() {
            match self.current() {
                Some(SyntaxKind::LBrace) => {
                    depth = depth.saturating_add(1);
                    self.bump();
                }
                Some(SyntaxKind::RBrace) => {
                    self.bump();
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        break;
                    }
                }
                _ => self.bump(),
            }
        }
        if depth > 0 {
            self.error(SyntaxErrorKind::UnterminatedBlock);
        }
        self.finish();
    }
}
