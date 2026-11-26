use crate::ast::{FocusDef, FocusTree, RawItem};
use crate::lex::TokenKind;

use super::super::core::{ParseError, Parser};

impl Parser<'_> {
    pub(in crate::parser) fn parse_focus_tree(&mut self) -> Result<FocusTree, ParseError> {
        let offset = self.peek().span;
        self.advance();
        let name = self.atom()?;
        self.expect(TokenKind::LBrace, "`{` after focus tree name")?;
        let mut fields = Vec::new();
        let mut focuses = Vec::new();
        loop {
            if self.peek_kind() == TokenKind::Comment {
                let comment = self.peek().text.clone();
                self.advance();
                fields.push(RawItem::Comment(comment));
                continue;
            }
            if self.peek_kind() == TokenKind::RBrace {
                self.advance();
                break;
            }
            if self.peek_kind() == TokenKind::Eof {
                return Err(self.error("unterminated focus_tree block"));
            }
            if self.peek_ident() == Some("focus")
                && self
                    .significant(1)
                    .is_some_and(|token| token.kind == TokenKind::Ident)
                && self
                    .significant(2)
                    .is_some_and(|token| token.kind == TokenKind::LBrace)
            {
                self.advance();
                let focus_span = self.peek().span;
                let focus_name = self.atom()?;
                let body = self.parse_body()?;
                focuses.push(FocusDef {
                    name: focus_name,
                    span: focus_span,
                    body,
                });
            } else {
                let start = self.peek().span.start() as usize;
                let end = self.capture_raw_statement()?;
                fields.push(RawItem::Statement(
                    self.source[start..end].trim().to_owned(),
                ));
            }
        }
        Ok(FocusTree {
            name,
            span: offset,
            fields,
            focuses,
        })
    }
}
