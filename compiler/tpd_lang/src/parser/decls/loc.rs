use crate::ast::LocDef;
use crate::lex::TokenKind;

use super::super::core::{ParseError, Parser, unquote};

impl Parser<'_> {
    pub(in crate::parser) fn parse_loc(&mut self) -> Result<LocDef, ParseError> {
        let offset = self.peek().span;
        self.advance();
        let language = self.atom()?;
        self.expect(TokenKind::LBrace, "`{` after loc language")?;
        let mut entries = Vec::new();
        loop {
            self.skip_comments();
            if self.peek_kind() == TokenKind::RBrace {
                self.advance();
                break;
            }
            if self.peek_kind() == TokenKind::Eof {
                return Err(self.error("unterminated loc block"));
            }
            let key = self.atom()?;
            self.expect(TokenKind::Eq, "`=` after localisation key")?;
            self.skip_comments();
            let token = self.peek().clone();
            if token.kind != TokenKind::String {
                return Err(self.error("expected a quoted localisation text"));
            }
            self.advance();
            entries.push((key, unquote(&token.text)));
        }
        Ok(LocDef {
            language,
            span: offset,
            entries,
        })
    }
}
