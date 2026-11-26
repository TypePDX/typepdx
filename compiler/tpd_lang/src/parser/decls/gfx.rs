use crate::ast::GfxDecl;

use super::super::core::{ParseError, Parser};

impl Parser<'_> {
    pub(in crate::parser) fn parse_gfx(&mut self) -> Result<GfxDecl, ParseError> {
        let (name, span, body) = self.parse_named_body()?;
        Ok(GfxDecl { name, span, body })
    }
}
