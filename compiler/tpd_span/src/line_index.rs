//! Byte offset to line/column mapping for diagnostics and reporting.

/// A one-based line number and a one-based byte-based column.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub struct LineColumn {
    /// One-based line number.
    pub line: u32,
    /// One-based byte column within the line.
    pub column: u32,
}

/// Precomputed line starts of a text.
///
/// Construct once per rendered file; `line_column` is a binary search over the stored
/// offsets.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LineIndex {
    starts: Vec<u32>,
}

impl LineIndex {
    /// Builds the index from decoded text.
    #[must_use]
    pub fn new(text: &str) -> Self {
        let mut starts = Vec::new();
        starts.push(0);
        for (offset, byte) in text.bytes().enumerate() {
            if byte == b'\n' {
                let next = u32::try_from(offset + 1).unwrap_or(u32::MAX);
                starts.push(next);
            }
        }
        Self { starts }
    }

    /// Maps a byte offset to a one-based line and column.
    ///
    /// Offsets past the end of the text map to the last line.
    #[must_use]
    pub fn line_column(&self, byte_offset: u32) -> LineColumn {
        let index = self
            .starts
            .partition_point(|start| *start <= byte_offset)
            .saturating_sub(1);
        let start = self.starts.get(index).copied().unwrap_or(0);
        let line = u32::try_from(index.saturating_add(1)).unwrap_or(u32::MAX);
        LineColumn {
            line,
            column: byte_offset.saturating_sub(start).saturating_add(1),
        }
    }

    /// Byte offset where a one-based line starts, when the line exists.
    #[must_use]
    pub fn line_start(&self, line: u32) -> Option<u32> {
        let index = line.checked_sub(1)?;
        usize::try_from(index)
            .ok()
            .and_then(|index| self.starts.get(index))
            .copied()
    }

    /// Number of lines, counting the final unterminated line.
    #[must_use]
    pub fn line_count(&self) -> u32 {
        u32::try_from(self.starts.len()).unwrap_or(u32::MAX)
    }

    /// True when no line was recorded (only possible for an empty index).
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.starts.is_empty()
    }
}
