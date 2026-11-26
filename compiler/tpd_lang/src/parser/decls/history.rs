use crate::ast::CountryHistoryDef;

use super::super::core::{ParseError, Parser};

impl Parser<'_> {
    pub(in crate::parser) fn parse_country_history(
        &mut self,
    ) -> Result<CountryHistoryDef, ParseError> {
        let (tag, span, body) = self.parse_named_body()?;
        Ok(CountryHistoryDef { tag, span, body })
    }
}
