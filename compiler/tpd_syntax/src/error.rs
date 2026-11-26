//! Syntax diagnostics.

use std::fmt;

use tpd_diag::Diagnostic;
use tpd_span::{Name, Span};

use crate::SyntaxKind;

/// Classification of a syntax error.
///
/// The enum is locale-free: rendering to user-facing text is a separate step so the
/// parser stays cheap and the CLI controls the final wording.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SyntaxErrorKind {
    /// A quoted string reached the end of the line or input.
    UnterminatedString,
    /// A CWT `[...]` suffix reached the end of the line or input.
    UnterminatedBracket,
    /// A `{` was not closed before the end of the input.
    ///
    /// PDX script is closed at the end of input like the engine does, so this is reported
    /// only for CWT config, which keeps the strict grammar.
    UnterminatedBlock,
    /// Input ended where a statement or value was required.
    UnexpectedEof,
    /// A token appeared where the grammar did not allow it.
    UnexpectedToken {
        /// The offending token kind.
        found: SyntaxKind,
    },
    /// A statement key was not followed by an operator.
    ExpectedOperator {
        /// The token found instead, when one was present.
        found: Option<SyntaxKind>,
    },
    /// An operator was not followed by a value.
    ExpectedValue {
        /// The token found instead, when one was present.
        found: Option<SyntaxKind>,
    },
    /// Block nesting exceeded the parser limit; the rest was recovered without recursion.
    RecursionLimit,
}

impl fmt::Display for SyntaxErrorKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnterminatedString => formatter.write_str("unterminated string literal"),
            Self::UnterminatedBracket => formatter.write_str("unterminated `[...]` bracket"),
            Self::UnterminatedBlock => formatter.write_str("unterminated block"),
            Self::UnexpectedEof => formatter.write_str("unexpected end of file"),
            Self::UnexpectedToken { found } => {
                write!(formatter, "unexpected token: {found:?}")
            }
            Self::ExpectedOperator { found: Some(found) } => {
                write!(formatter, "expected an operator, found {found:?}")
            }
            Self::ExpectedOperator { found: None } => {
                formatter.write_str("expected an operator, found end of file")
            }
            Self::ExpectedValue { found: Some(found) } => {
                write!(formatter, "expected a value, found {found:?}")
            }
            Self::ExpectedValue { found: None } => {
                formatter.write_str("expected a value, found end of file")
            }
            Self::RecursionLimit => formatter.write_str("block nesting limit exceeded"),
        }
    }
}

/// One syntax error with its byte span.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyntaxError {
    /// Byte range of the offending text.
    pub span: Span,
    /// What went wrong.
    pub kind: SyntaxErrorKind,
}

impl SyntaxError {
    /// Creates a syntax error.
    #[must_use]
    pub fn new(span: Span, kind: SyntaxErrorKind) -> Self {
        Self { span, kind }
    }

    /// Converts the error into a shared diagnostic for a project-relative path.
    #[must_use]
    pub fn into_diagnostic(self, path: Name) -> Diagnostic {
        Diagnostic::uncoded_error_at(self.kind.to_string(), &path, self.span)
    }
}

impl fmt::Display for SyntaxError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.kind, formatter)
    }
}
