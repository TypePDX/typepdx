//! Byte-oriented lexer for PDX script and CWT config.
//!
//! Classification is done on bytes: ASCII bytes are structural, everything else (UTF-8
//! continuation bytes and Latin-1 characters) is word content. Every token therefore ends
//! on an ASCII byte, which is always a character boundary, so token spans slice the
//! decoded text safely.

use tpd_span::Span;

use crate::error::{SyntaxError, SyntaxErrorKind};
use crate::syntax_kind::SyntaxKind;

/// Grammar flavour: CWT config adds bracket keys, angle references and `|` unions.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum LexMode {
    /// Hearts of Iron IV PDX script.
    Pdx,
    /// CWTools schema configuration.
    Cwt,
}

/// One lexed token with its byte span in the decoded text.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct Token {
    /// Token kind.
    pub kind: SyntaxKind,
    /// Byte range in the decoded text.
    pub span: Span,
}

/// Result of lexing: tokens covering the whole input plus lexer errors.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Lexed {
    /// Tokens in source order; spans do not overlap and cover every byte.
    pub tokens: Vec<Token>,
    /// Lexer-level errors, for example unterminated strings.
    pub errors: Vec<SyntaxError>,
}

/// Lexes decoded text.
#[must_use]
pub fn lex(text: &str, mode: LexMode) -> Lexed {
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut tokens = Vec::with_capacity(len / 4 + 8);
    let mut errors = Vec::new();
    let mut index = 0;

    if text.starts_with('\u{feff}') {
        push(&mut tokens, SyntaxKind::Bom, 0, 3);
        index = 3;
    }

    while index < len {
        let start = index;
        let byte = bytes[index];
        match byte {
            b' ' | b'\t' | b'\r' | b'\n' => {
                while index < len && matches!(bytes[index], b' ' | b'\t' | b'\r' | b'\n') {
                    index += 1;
                }
                push(&mut tokens, SyntaxKind::Whitespace, start, index);
            }
            b'#' => {
                while index < len && !matches!(bytes[index], b'\n' | b'\r') {
                    index += 1;
                }
                push(&mut tokens, SyntaxKind::Comment, start, index);
            }
            b'"' => {
                index += 1;
                let mut terminated = false;
                while index < len {
                    match bytes[index] {
                        b'\\' => {
                            index += 1;
                            if index < len {
                                index += char_len(text, index);
                            }
                        }
                        b'"' => {
                            index += 1;
                            terminated = true;
                            break;
                        }
                        b'\n' | b'\r' => break,
                        _ => index += char_len(text, index),
                    }
                }
                if !terminated {
                    errors.push(SyntaxError::new(
                        Span::new(start, index),
                        SyntaxErrorKind::UnterminatedString,
                    ));
                }
                push(&mut tokens, SyntaxKind::String, start, index);
            }
            b'{' => {
                index += 1;
                push(&mut tokens, SyntaxKind::LBrace, start, index);
            }
            b'}' => {
                index += 1;
                push(&mut tokens, SyntaxKind::RBrace, start, index);
            }
            b'=' => {
                index += 1;
                let kind = if bytes.get(index) == Some(&b'=') {
                    index += 1;
                    SyntaxKind::Eq2
                } else {
                    SyntaxKind::Eq
                };
                push(&mut tokens, kind, start, index);
            }
            b'<' => {
                if mode == LexMode::Cwt
                    && let Some(end) = scan_angle_ref(bytes, text, index)
                {
                    index = end;
                    push(&mut tokens, SyntaxKind::AngleRef, start, index);
                    continue;
                }
                index += 1;
                let kind = match bytes.get(index) {
                    Some(b'=') => {
                        index += 1;
                        SyntaxKind::Le
                    }
                    Some(b'>') => {
                        index += 1;
                        SyntaxKind::Neq
                    }
                    _ => SyntaxKind::Lt,
                };
                push(&mut tokens, kind, start, index);
            }
            b'>' => {
                index += 1;
                let kind = if bytes.get(index) == Some(&b'=') {
                    index += 1;
                    SyntaxKind::Ge
                } else {
                    SyntaxKind::Gt
                };
                push(&mut tokens, kind, start, index);
            }
            b'!' if bytes.get(index + 1) == Some(&b'=') => {
                index += 2;
                push(&mut tokens, SyntaxKind::Neq, start, index);
            }
            b'?' if bytes.get(index + 1) == Some(&b'=') => {
                index += 2;
                push(&mut tokens, SyntaxKind::Qeq, start, index);
            }
            b'|' if mode == LexMode::Cwt => {
                index += 1;
                push(&mut tokens, SyntaxKind::Pipe, start, index);
            }
            b'[' if mode == LexMode::Cwt => {
                if let Some(end) = scan_bracket(bytes, index) {
                    index = end;
                    push(&mut tokens, SyntaxKind::BracketedId, start, index);
                } else {
                    index = len;
                    errors.push(SyntaxError::new(
                        Span::new(start, index),
                        SyntaxErrorKind::UnterminatedBracket,
                    ));
                    push(&mut tokens, SyntaxKind::ErrorToken, start, index);
                }
            }
            _ => {
                index = scan_word(bytes, text, index, mode);
                if mode == LexMode::Cwt && bytes.get(index) == Some(&b'[') {
                    if let Some(end) = scan_bracket(bytes, index) {
                        index = end;
                        push(&mut tokens, SyntaxKind::BracketedId, start, index);
                    } else {
                        errors.push(SyntaxError::new(
                            Span::new(start, len),
                            SyntaxErrorKind::UnterminatedBracket,
                        ));
                        index = len;
                        push(&mut tokens, SyntaxKind::ErrorToken, start, index);
                    }
                } else {
                    push(&mut tokens, SyntaxKind::Word, start, index);
                }
            }
        }
    }

    Lexed { tokens, errors }
}

fn push(tokens: &mut Vec<Token>, kind: SyntaxKind, start: usize, end: usize) {
    tokens.push(Token {
        kind,
        span: Span::new(start, end),
    });
}

/// Bytes that end a word in the given mode.
fn is_word_delimiter(byte: u8, mode: LexMode) -> bool {
    matches!(
        byte,
        b' ' | b'\t' | b'\r' | b'\n' | b'{' | b'}' | b'"' | b'#' | b'=' | b'<' | b'>'
    ) || (mode == LexMode::Cwt && matches!(byte, b'[' | b'|'))
}

/// Scans a word starting at `start`, returning the end offset.
fn scan_word(bytes: &[u8], text: &str, start: usize, mode: LexMode) -> usize {
    let mut index = start;
    while index < bytes.len() {
        let byte = bytes[index];
        if is_word_delimiter(byte, mode) {
            break;
        }
        // `!=` and `?=` are operators, not word content.
        if matches!(byte, b'!' | b'?') && bytes.get(index + 1) == Some(&b'=') {
            break;
        }
        index += char_len(text, index);
    }
    if index == start {
        index += char_len(text, start);
    }
    index
}

/// Scans a `[...]` suffix, returning the offset just past `]`.
fn scan_bracket(bytes: &[u8], start: usize) -> Option<usize> {
    let mut index = start + 1;
    while index < bytes.len() {
        match bytes[index] {
            b']' => return Some(index + 1),
            b'\\' => return None,
            _ => index += 1,
        }
    }
    None
}

/// Scans a `<type>` reference, returning the offset just past `>`.
fn scan_angle_ref(bytes: &[u8], text: &str, start: usize) -> Option<usize> {
    let mut index = start + 1;
    while index < bytes.len() {
        match bytes[index] {
            b'>' => return (index > start + 1).then_some(index + 1),
            b' ' | b'\t' | b'\r' | b'\n' | b'{' | b'}' | b'"' | b'#' | b'=' | b'<' => {
                return None;
            }
            _ => index += char_len(text, index),
        }
    }
    None
}

/// Byte length of the character starting at `at`.
fn char_len(text: &str, at: usize) -> usize {
    text.get(at..)
        .and_then(|rest| rest.chars().next())
        .map_or(1, char::len_utf8)
}
