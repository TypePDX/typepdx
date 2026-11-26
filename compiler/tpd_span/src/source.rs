//! Decoded source text that can reproduce its input bytes.

use std::sync::Arc;

use crate::{Encoding, LineIndex, Span};

/// Decoded source text together with the encoding needed to reproduce the input bytes.
///
/// `SourceText` is cheap to clone: the text is shared through an [`Arc`]. Latin-1 input
/// additionally keeps the original bytes so that re-encoding is exact even for byte
/// sequences that are not valid UTF-8.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SourceText {
    text: Arc<str>,
    encoding: Encoding,
    original: Option<Arc<[u8]>>,
}

impl SourceText {
    /// Decodes input bytes.
    ///
    /// Valid UTF-8 is kept as UTF-8. Any other byte sequence is decoded as Latin-1,
    /// preserving a one-to-one mapping between bytes and characters.
    #[must_use]
    pub fn decode(bytes: &[u8]) -> Self {
        match std::str::from_utf8(bytes) {
            Ok(text) => Self {
                text: Arc::from(text),
                encoding: Encoding::Utf8,
                original: None,
            },
            Err(_) => {
                let text: String = bytes.iter().map(|byte| char::from(*byte)).collect();
                Self {
                    text: Arc::from(text.as_str()),
                    encoding: Encoding::Latin1,
                    original: Some(Arc::from(bytes)),
                }
            }
        }
    }

    /// Creates source text from a Rust string, assuming UTF-8.
    #[must_use]
    pub fn from_utf8(text: impl Into<String>) -> Self {
        Self {
            text: Arc::from(text.into().as_str()),
            encoding: Encoding::Utf8,
            original: None,
        }
    }

    /// Decoded text.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Encoding used for decoding.
    #[must_use]
    pub const fn encoding(&self) -> Encoding {
        self.encoding
    }

    /// Length of the decoded text in bytes.
    #[must_use]
    pub fn len(&self) -> usize {
        self.text.len()
    }

    /// True when the decoded text is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// Span covering the whole text.
    #[must_use]
    pub fn span(&self) -> Span {
        Span::new(0, self.text.len())
    }

    /// Text covered by a span, when the span is on a character boundary.
    #[must_use]
    pub fn slice(&self, span: Span) -> Option<&str> {
        let range = span.to_usize_range();
        self.text.get(range)
    }

    /// Line index for this text.
    #[must_use]
    pub fn line_index(&self) -> LineIndex {
        LineIndex::new(&self.text)
    }

    /// Reproduces the input bytes.
    ///
    /// For Latin-1 sources this returns the stored original bytes; for UTF-8 sources it
    /// re-encodes the text, which is byte-identical to the input by construction.
    #[must_use]
    pub fn to_bytes(&self) -> Vec<u8> {
        match &self.original {
            Some(bytes) => bytes.to_vec(),
            None => self.text.as_bytes().to_vec(),
        }
    }

    /// True when re-encoding reproduces exactly `bytes`.
    #[must_use]
    pub fn matches_bytes(&self, bytes: &[u8]) -> bool {
        match &self.original {
            Some(original) => original.as_ref() == bytes,
            None => self.text.as_bytes() == bytes,
        }
    }
}

impl From<&str> for SourceText {
    fn from(text: &str) -> Self {
        Self {
            text: Arc::from(text),
            encoding: Encoding::Utf8,
            original: None,
        }
    }
}

impl From<String> for SourceText {
    fn from(text: String) -> Self {
        Self {
            text: Arc::from(text.as_str()),
            encoding: Encoding::Utf8,
            original: None,
        }
    }
}
