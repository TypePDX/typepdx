//! Source encodings.

use serde::{Deserialize, Serialize};

/// Encoding used to turn source bytes into text.
///
/// PDX script is nominally UTF-8, but shipped files and total conversions sometimes
/// contain legacy bytes. Decoding falls back to Latin-1 for such input so that every
/// byte sequence has an exact textual representation.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Encoding {
    /// The input was valid UTF-8.
    Utf8,
    /// The input was decoded byte for byte as ISO-8859-1.
    Latin1,
}

impl Encoding {
    /// Lowercase label used in reports and cache keys.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Utf8 => "utf-8",
            Self::Latin1 => "latin-1",
        }
    }
}
