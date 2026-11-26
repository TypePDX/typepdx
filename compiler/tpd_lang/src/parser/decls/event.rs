use tpd_span::Name;

use crate::ast::EventDef;

use super::super::core::{ParseError, Parser};

impl Parser<'_> {
    pub(in crate::parser) fn parse_event(&mut self, kind: &str) -> Result<EventDef, ParseError> {
        let offset = self.peek().span;
        let kind = Name::new(kind);
        self.advance();
        let id = self.atom()?;
        let body = self.parse_body()?;
        Ok(EventDef {
            kind,
            id,
            span: offset,
            body,
        })
    }
}
