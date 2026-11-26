use crate::ast::CopyDef;

use super::super::core::{ParseError, Parser};

impl Parser<'_> {
    pub(in crate::parser) fn parse_copy(&mut self) -> Result<CopyDef, ParseError> {
        let offset = self.peek().span;
        self.advance();
        let name = self.atom()?;
        let body = self.parse_body()?;
        Ok(CopyDef {
            name,
            span: offset,
            body,
        })
    }
}
