use crate::ast::TechnologyDef;

use super::super::core::{ParseError, Parser};

impl Parser<'_> {
    pub(in crate::parser) fn parse_technology(&mut self) -> Result<TechnologyDef, ParseError> {
        let offset = self.peek().span;
        self.advance();
        let id = self.atom()?;
        if self.peek_ident() != Some("in") {
            return Err(self.error("expected `in <folder>` after technology id"));
        }
        self.advance();
        let folder = self.atom()?;
        let body = self.parse_body()?;
        Ok(TechnologyDef {
            id,
            folder,
            span: offset,
            body,
        })
    }
}
