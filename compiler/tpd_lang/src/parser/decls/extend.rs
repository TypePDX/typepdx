use tpd_span::Name;

use crate::ast::{Extend, ExtendOp};
use crate::lex::TokenKind;

use super::super::core::{ParseError, Parser};

impl Parser<'_> {
    pub(in crate::parser) fn parse_extend(&mut self) -> Result<Extend, ParseError> {
        let offset = self.peek().span;
        self.advance();
        let kind = self.atom()?;
        let target = self.atom()?;
        self.expect(TokenKind::LBrace, "`{` after extend target")?;
        let mut ops = Vec::new();
        loop {
            self.skip_comments();
            if self.peek_kind() == TokenKind::RBrace {
                self.advance();
                break;
            }
            if self.peek_kind() == TokenKind::Eof {
                return Err(self.error("unterminated extend block"));
            }
            let operation = self
                .peek_ident()
                .ok_or_else(|| {
                    self.error("expected `merge`, `replace` or `remove` in extend block")
                })?
                .to_owned();
            self.advance();
            let (body, body_span) = self.capture_body()?;
            match operation.as_str() {
                "merge" => ops.push(ExtendOp::Merge(crate::body::parse_body(&body, body_span))),
                "replace" => ops.push(ExtendOp::Replace(crate::body::parse_body(&body, body_span))),
                "remove" => {
                    let keys = body
                        .split(|character: char| character.is_whitespace() || character == ',')
                        .map(str::trim)
                        .filter(|key| !key.is_empty() && !key.starts_with('#'))
                        .map(Name::new)
                        .collect();
                    ops.push(ExtendOp::Remove(keys));
                }
                other => {
                    return Err(self.error(format!(
                        "unknown extend operation `{other}` (expected merge, replace, remove)"
                    )));
                }
            }
        }
        Ok(Extend {
            kind,
            target,
            span: offset,
            ops,
        })
    }
}
