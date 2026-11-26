use crate::ast::CharacterDef;

use super::super::core::{ParseError, Parser};

impl Parser<'_> {
    pub(in crate::parser) fn parse_character(&mut self) -> Result<CharacterDef, ParseError> {
        let (id, span, body) = self.parse_named_body()?;
        Ok(CharacterDef { id, span, body })
    }
}
