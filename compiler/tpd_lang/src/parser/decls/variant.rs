use tpd_span::Name;

use crate::ast::{Guard, Item, Variant, VariantCase, VariantKind};
use crate::lex::TokenKind;

use super::super::core::{ParseError, Parser};

impl Parser<'_> {
    pub(in crate::parser) fn parse_variant(
        &mut self,
        kind: VariantKind,
    ) -> Result<Variant, ParseError> {
        let offset = self.peek().span;
        self.advance();
        let name = self.atom()?;
        let mut hook = Name::new("on_startup");
        if self.peek_ident() == Some("on") {
            self.advance();
            hook = self.atom()?;
        }
        self.expect(TokenKind::LBrace, "`{` after variant name")?;
        let mut cases = Vec::new();
        loop {
            self.skip_comments();
            if self.peek_kind() == TokenKind::RBrace {
                self.advance();
                break;
            }
            if self.peek_kind() == TokenKind::Eof {
                return Err(self.error("unterminated variant block"));
            }
            if self.peek_ident() == Some("when") {
                self.advance();
                let guards = self.parse_guards()?;
                self.expect(TokenKind::LBrace, "`{` after variant guard")?;
                let items = self.parse_variant_items()?;
                cases.push(VariantCase {
                    guards,
                    items,
                    is_default: false,
                });
            } else if self.peek_ident() == Some("else") {
                self.advance();
                if cases.iter().any(|case| case.is_default) {
                    return Err(self.error("duplicate `else` branch in variant"));
                }
                self.expect(TokenKind::LBrace, "`{` after variant `else`")?;
                let items = self.parse_variant_items()?;
                cases.push(VariantCase {
                    guards: Vec::new(),
                    items,
                    is_default: true,
                });
            } else {
                return Err(
                    self.error("expected `when <guard> { ... }` or `else { ... }` in variant")
                );
            }
        }
        Ok(Variant {
            name,
            kind,
            hook,
            span: offset,
            cases,
        })
    }

    fn parse_variant_items(&mut self) -> Result<Vec<Item>, ParseError> {
        let mut items = Vec::new();
        loop {
            self.skip_comments();
            if self.peek_kind() == TokenKind::RBrace {
                self.advance();
                break;
            }
            if self.peek_kind() == TokenKind::Eof {
                return Err(self.error("unterminated variant case"));
            }
            items.push(self.parse_item()?);
        }
        Ok(items)
    }

    fn parse_guards(&mut self) -> Result<Vec<Guard>, ParseError> {
        let mut guards = Vec::new();
        loop {
            let token = self.peek().clone();
            let name = match token.kind {
                TokenKind::Ident => token.text,
                _ => return Err(self.error("expected a variant guard")),
            };
            self.advance();
            let guard = match name.as_str() {
                "game_rule" => {
                    self.expect(TokenKind::LParen, "`(` after game_rule")?;
                    let rule = self.atom()?;
                    self.expect(TokenKind::RParen, "`)` after game_rule argument")?;
                    self.expect(TokenKind::Eq, "`=` after game_rule(...)")?;
                    let option = self.atom()?;
                    Guard::GameRule { rule, option }
                }
                "has_dlc" => {
                    self.expect(TokenKind::LParen, "`(` after has_dlc")?;
                    let dlc = self.atom()?;
                    self.expect(TokenKind::RParen, "`)` after has_dlc argument")?;
                    Guard::Dlc { name: dlc }
                }
                other => {
                    return Err(self.error(format!(
                        "unknown variant guard `{other}` (expected game_rule or has_dlc)"
                    )));
                }
            };
            guards.push(guard);
            if self.peek_ident() == Some("and") {
                self.advance();
            } else {
                break;
            }
        }
        Ok(guards)
    }
}
