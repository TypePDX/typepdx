use crate::ast::{DecisionCategoryDef, DecisionDef};

use super::super::core::{ParseError, Parser};

impl Parser<'_> {
    pub(in crate::parser) fn parse_decision_category(
        &mut self,
    ) -> Result<DecisionCategoryDef, ParseError> {
        let (id, span, body) = self.parse_named_body()?;
        Ok(DecisionCategoryDef { id, span, body })
    }

    pub(in crate::parser) fn parse_decision(&mut self) -> Result<DecisionDef, ParseError> {
        let offset = self.peek().span;
        self.advance();
        let id = self.atom()?;
        if self.peek_ident() != Some("in") {
            return Err(self.error("expected `in <category>` after decision id"));
        }
        self.advance();
        let category = self.atom()?;
        let body = self.parse_body()?;
        Ok(DecisionDef {
            id,
            category,
            span: offset,
            body,
        })
    }
}
