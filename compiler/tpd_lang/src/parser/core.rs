use tpd_span::{Name, Span};

use crate::ast::{Body, Item, TpdFile, VariantKind};
use crate::lex::{LexError, Token, TokenKind, lex};

/// Parser error.
#[derive(Debug, Clone, Eq, PartialEq, thiserror::Error)]
#[error("{message}")]
pub struct ParseError {
    /// Human-readable message.
    pub message: String,
    /// Byte span of the problem.
    pub span: Span,
}

impl From<LexError> for ParseError {
    fn from(error: LexError) -> Self {
        Self {
            message: error.message,
            span: error.span,
        }
    }
}

/// Parses a `.tpd` source.
///
/// # Errors
///
/// Returns the first structural error with its byte span.
pub fn parse_tpd(source: &str) -> Result<TpdFile, ParseError> {
    let tokens = lex(source)?;
    let eof = tokens.last().cloned().unwrap_or(Token {
        kind: TokenKind::Eof,
        text: String::new(),
        span: Span::empty(0),
    });
    let mut parser = Parser {
        source,
        tokens,
        eof,
        pos: 0,
        module: None,
        items: Vec::new(),
    };
    parser.parse_file()?;
    Ok(TpdFile {
        module: parser.module,
        items: parser.items,
    })
}

pub(super) struct Parser<'a> {
    pub(super) source: &'a str,
    tokens: Vec<Token>,
    eof: Token,
    pos: usize,
    module: Option<Name>,
    items: Vec<Item>,
}

impl Parser<'_> {
    fn parse_file(&mut self) -> Result<(), ParseError> {
        loop {
            self.skip_comments();
            if self.peek_kind() == TokenKind::Eof {
                return Ok(());
            }
            if self.peek_ident() == Some("module") {
                self.advance();
                let name = self.atom()?;
                if self.module.replace(name).is_some() {
                    return Err(self.error("duplicate `module` declaration"));
                }
            } else {
                let item = self.parse_item()?;
                self.items.push(item);
            }
        }
    }

    pub(super) fn parse_item(&mut self) -> Result<Item, ParseError> {
        let token = self.peek().clone();
        let name = match token.kind {
            TokenKind::Ident => token.text,
            _ => return Err(self.error("expected a TypePDX declaration")),
        };
        match name.as_str() {
            "focus_tree" => self.parse_focus_tree().map(Item::FocusTree),
            "idea" => self.parse_idea().map(Item::Idea),
            "extend" => self.parse_extend().map(Item::Extend),
            "variant" => self
                .parse_variant(VariantKind::Runtime)
                .map(Item::Variant),
            "slice" => self.parse_variant(VariantKind::Slice).map(Item::Variant),
            "game_rule" => self.parse_game_rule().map(Item::GameRule),
            "copy" => self.parse_copy().map(Item::Copy),
            "loc" => self.parse_loc().map(Item::Localisation),
            "gfx" => self.parse_gfx().map(Item::Gfx),
            "character" => self.parse_character().map(Item::Character),
            "country_history" => self.parse_country_history().map(Item::CountryHistory),
            "technology" => self.parse_technology().map(Item::Technology),
            "decision_category" => self
                .parse_decision_category()
                .map(Item::DecisionCategory),
            "decision" => self.parse_decision().map(Item::Decision),
            other if other.ends_with("_event") => self.parse_event(other).map(Item::Event),
            other => Err(self.error(format!(
                "unknown TypePDX declaration `{other}` (expected focus_tree, idea, *_event, extend, game_rule, variant, slice, copy, loc, gfx, character, country_history, technology, decision, decision_category)"
            ))),
        }
    }

    pub(super) fn parse_named_body(&mut self) -> Result<(Name, Span, Body), ParseError> {
        let span = self.peek().span;
        self.advance();
        let name = self.atom()?;
        let body = self.parse_body()?;
        Ok((name, span, body))
    }

    /// Captures a `{ ... }` body and parses it into its owned representation.
    pub(super) fn parse_body(&mut self) -> Result<Body, ParseError> {
        let (text, span) = self.capture_body()?;
        Ok(crate::body::parse_body(&text, span))
    }

    /// Captures the raw text inside a `{ ... }` body (outer braces excluded).
    pub(super) fn capture_body(&mut self) -> Result<(String, Span), ParseError> {
        self.expect(TokenKind::LBrace, "`{` before typed body")?;
        let inner_start = self.source_position_after_last();
        let mut depth = 1_usize;
        loop {
            let token = self.peek().clone();
            match token.kind {
                TokenKind::LBrace => {
                    depth = depth.saturating_add(1);
                    self.advance();
                }
                TokenKind::RBrace => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        let inner_end = token.span.start() as usize;
                        self.advance();
                        return Ok((
                            self.source[inner_start..inner_end].to_owned(),
                            Span::new(inner_start, inner_end),
                        ));
                    }
                    self.advance();
                }
                TokenKind::Eof => return Err(self.error("unterminated `{` body")),
                _ => self.advance(),
            }
        }
    }

    /// Consumes a raw PDX `key operator value` statement and returns its end offset.
    pub(super) fn capture_raw_statement(&mut self) -> Result<usize, ParseError> {
        if !matches!(self.peek_kind(), TokenKind::Ident | TokenKind::String) {
            return Err(self.error("expected a PDX field name"));
        }
        self.advance();
        self.skip_comments();
        self.expect(TokenKind::Eq, "`=` after field name")?;
        self.skip_comments();
        match self.peek_kind() {
            TokenKind::LBrace => {
                let mut depth = 0_usize;
                loop {
                    let token = self.peek().clone();
                    match token.kind {
                        TokenKind::LBrace => {
                            depth = depth.saturating_add(1);
                            self.advance();
                        }
                        TokenKind::RBrace => {
                            depth = depth.saturating_sub(1);
                            let end = token.span.end() as usize;
                            self.advance();
                            if depth == 0 {
                                return Ok(end);
                            }
                        }
                        TokenKind::Eof => return Err(self.error("unterminated `{` value")),
                        _ => self.advance(),
                    }
                }
            }
            TokenKind::Eof | TokenKind::RBrace => Err(self.error("missing field value")),
            _ => {
                let end = self.peek().span.end() as usize;
                self.advance();
                Ok(end)
            }
        }
    }

    fn source_position_after_last(&self) -> usize {
        self.tokens
            .get(self.pos.saturating_sub(1))
            .map_or(0, |token| token.span.end() as usize)
    }

    pub(super) fn atom(&mut self) -> Result<Name, ParseError> {
        self.skip_comments();
        let token = self.peek().clone();
        match token.kind {
            TokenKind::Ident => {
                self.advance();
                Ok(Name::new(token.text))
            }
            TokenKind::String => {
                self.advance();
                Ok(Name::new(unquote(&token.text)))
            }
            _ => Err(self.error("expected an identifier")),
        }
    }

    pub(super) fn expect(&mut self, kind: TokenKind, expected: &str) -> Result<(), ParseError> {
        self.skip_comments();
        if self.peek_kind() == kind {
            self.advance();
            Ok(())
        } else {
            Err(self.error(format!("expected {expected}")))
        }
    }

    pub(super) fn skip_comments(&mut self) {
        while self.peek_kind() == TokenKind::Comment {
            self.pos = self.pos.saturating_add(1);
        }
    }

    pub(super) fn advance(&mut self) {
        if self.pos < self.tokens.len().saturating_sub(1) {
            self.pos = self.pos.saturating_add(1);
        }
    }

    pub(super) fn peek(&self) -> &Token {
        self.tokens.get(self.pos).unwrap_or(&self.eof)
    }

    pub(super) fn peek_kind(&self) -> TokenKind {
        self.peek().kind
    }

    pub(super) fn peek_ident(&self) -> Option<&str> {
        let token = self.peek();
        (token.kind == TokenKind::Ident).then_some(token.text.as_str())
    }

    pub(super) fn significant(&self, offset: usize) -> Option<&Token> {
        self.tokens
            .get(self.pos..)
            .unwrap_or_default()
            .iter()
            .filter(|token| token.kind != TokenKind::Comment)
            .nth(offset)
    }

    pub(super) fn error(&self, message: impl Into<String>) -> ParseError {
        ParseError {
            message: message.into(),
            span: self.peek().span,
        }
    }
}

pub(super) fn unquote(text: &str) -> String {
    let trimmed = text.trim();
    let unquoted = trimmed
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or(trimmed);
    unquoted.to_owned()
}
