//! Lexer for the TypePDX `.tpd` surface syntax.
//!
//! The lexer only distinguishes identifiers/atoms, strings, braces, parentheses, commas,
//! `=`, comments and end of input. Raw PDX bodies are captured from the original source by
//! brace matching, so their internal grammar stays the responsibility of `tpd_syntax`.

use tpd_span::Span;

/// Token kind.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash)]
pub enum TokenKind {
    /// Identifier or atom (`focus_tree`, `GER_x`, `test.1`, `yes`, ...).
    Ident,
    /// Quoted string, including the quotes.
    String,
    /// `{`
    LBrace,
    /// `}`
    RBrace,
    /// `(`
    LParen,
    /// `)`
    RParen,
    /// `,`
    Comma,
    /// `=`
    Eq,
    /// `# ...` or `// ...` comment; `text` always starts with `#`.
    Comment,
    /// End of input.
    Eof,
}

/// One lexed token.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct Token {
    /// Token kind.
    pub kind: TokenKind,
    /// Raw token text (for comments, normalised to `#`).
    pub text: String,
    /// Byte span in the source.
    pub span: Span,
}

/// Lexer error.
#[derive(Debug, Clone, Eq, PartialEq, thiserror::Error)]
#[error("{message}")]
pub struct LexError {
    /// Human-readable message.
    pub message: String,
    /// Byte span of the problem.
    pub span: Span,
}

/// Tokenises a `.tpd` source.
///
/// # Errors
///
/// Fails on unterminated strings or bytes that cannot start a token.
pub fn lex(source: &str) -> Result<Vec<Token>, LexError> {
    let bytes = source.as_bytes();
    let mut tokens = Vec::with_capacity(bytes.len() / 4 + 8);
    let mut index = 0_usize;
    while index < bytes.len() {
        let start = index;
        let byte = bytes[index];
        match byte {
            b' ' | b'\t' | b'\r' | b'\n' => {
                index = index.saturating_add(1);
            }
            b'#' => {
                while index < bytes.len() && bytes[index] != b'\n' {
                    index = index.saturating_add(1);
                }
                push(
                    &mut tokens,
                    TokenKind::Comment,
                    &source[start..index],
                    start,
                    index,
                );
            }
            b'/' if bytes.get(index + 1) == Some(&b'/') => {
                index = index.saturating_add(2);
                while index < bytes.len() && bytes[index] != b'\n' {
                    index = index.saturating_add(1);
                }
                let text = format!("#{}", &source[start + 2..index]);
                push(&mut tokens, TokenKind::Comment, &text, start, index);
            }
            b'{' => {
                index = index.saturating_add(1);
                push(&mut tokens, TokenKind::LBrace, "{", start, index);
            }
            b'}' => {
                index = index.saturating_add(1);
                push(&mut tokens, TokenKind::RBrace, "}", start, index);
            }
            b'(' => {
                index = index.saturating_add(1);
                push(&mut tokens, TokenKind::LParen, "(", start, index);
            }
            b')' => {
                index = index.saturating_add(1);
                push(&mut tokens, TokenKind::RParen, ")", start, index);
            }
            b',' => {
                index = index.saturating_add(1);
                push(&mut tokens, TokenKind::Comma, ",", start, index);
            }
            b'=' => {
                index = index.saturating_add(1);
                push(&mut tokens, TokenKind::Eq, "=", start, index);
            }
            b'"' => {
                index = index.saturating_add(1);
                let mut terminated = false;
                while index < bytes.len() {
                    match bytes[index] {
                        b'\\' => {
                            index = index.saturating_add(2).min(bytes.len());
                        }
                        b'"' => {
                            index = index.saturating_add(1);
                            terminated = true;
                            break;
                        }
                        b'\n' => break,
                        _ => index = index.saturating_add(1),
                    }
                }
                if !terminated {
                    return Err(LexError {
                        message: "unterminated string".to_owned(),
                        span: Span::new(start, index),
                    });
                }
                push(
                    &mut tokens,
                    TokenKind::String,
                    &source[start..index],
                    start,
                    index,
                );
            }
            _ => {
                while index < bytes.len() {
                    let candidate = bytes[index];
                    if candidate.is_ascii_whitespace()
                        || matches!(
                            candidate,
                            b'{' | b'}' | b'(' | b')' | b',' | b'=' | b'"' | b'#'
                        )
                    {
                        break;
                    }
                    index = index.saturating_add(1);
                }
                if index == start {
                    return Err(LexError {
                        message: format!("unexpected byte 0x{byte:02x}"),
                        span: Span::new(start, start.saturating_add(1)),
                    });
                }
                push(
                    &mut tokens,
                    TokenKind::Ident,
                    &source[start..index],
                    start,
                    index,
                );
            }
        }
    }
    tokens.push(Token {
        kind: TokenKind::Eof,
        text: String::new(),
        span: Span::empty(u32::try_from(source.len()).unwrap_or(u32::MAX)),
    });
    Ok(tokens)
}

fn push(tokens: &mut Vec<Token>, kind: TokenKind, text: &str, start: usize, end: usize) {
    tokens.push(Token {
        kind,
        text: text.to_owned(),
        span: Span::new(start, end),
    });
}
