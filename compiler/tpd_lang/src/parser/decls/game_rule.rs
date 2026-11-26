use crate::ast::{Body, GameRule, GameRuleOption};
use crate::lex::TokenKind;

use super::super::core::{ParseError, Parser};

impl Parser<'_> {
    pub(in crate::parser) fn parse_game_rule(&mut self) -> Result<GameRule, ParseError> {
        let offset = self.peek().span;
        self.advance();
        let name = self.atom()?;
        self.expect(TokenKind::LBrace, "`{` after game rule name")?;
        let mut default = None;
        let mut options = Vec::new();
        loop {
            self.skip_comments();
            if self.peek_kind() == TokenKind::RBrace {
                self.advance();
                break;
            }
            if self.peek_kind() == TokenKind::Eof {
                return Err(self.error("unterminated game_rule block"));
            }
            match self.peek_ident() {
                Some("default") => {
                    self.advance();
                    self.expect(TokenKind::Eq, "`=` after default")?;
                    default = Some(self.atom()?);
                }
                Some("option") => {
                    self.advance();
                    let option_span = self.peek().span;
                    let option_name = self.atom()?;
                    self.skip_comments();
                    let body = if self.peek_kind() == TokenKind::LBrace {
                        self.parse_body()?
                    } else {
                        Body::empty(tpd_span::Span::empty(option_span.end()))
                    };
                    options.push(GameRuleOption {
                        name: option_name,
                        span: option_span,
                        body,
                    });
                }
                _ => {
                    return Err(self.error("expected `default = ...` or `option <name> { ... }`"));
                }
            }
        }
        Ok(GameRule {
            name,
            span: offset,
            default,
            options,
        })
    }
}
