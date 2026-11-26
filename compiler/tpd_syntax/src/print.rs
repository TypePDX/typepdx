//! Byte-exact printing of a parsed file.
//!
//! The verbatim printer is the round-trip contract of the syntax layer: re-encoding the
//! lossless tree reproduces the input bytes, including BOM, CRLF, comments and invalid
//! UTF-8 (which is decoded as Latin-1 and re-encoded from the stored original bytes).

use crate::parser::Parse;

/// Reproduces the parsed input byte-exactly.
#[must_use]
pub fn print_verbatim(parse: &Parse) -> Vec<u8> {
    parse.to_bytes()
}
