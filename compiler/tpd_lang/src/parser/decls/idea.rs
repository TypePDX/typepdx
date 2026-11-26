use crate::ast::Idea;

use super::super::core::{ParseError, Parser};

impl Parser<'_> {
    pub(in crate::parser) fn parse_idea(&mut self) -> Result<Idea, ParseError> {
        let offset = self.peek().span;
        self.advance();
        let name = self.atom()?;
        let mut category = None;
        if self.peek_ident() == Some("in") {
            self.advance();
            category = Some(self.atom()?);
        }
        let body = self.parse_body()?;
        Ok(Idea {
            name,
            category,
            span: offset,
            body,
        })
    }
}
