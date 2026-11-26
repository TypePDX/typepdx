//! Typed file handles shared by every compiler stage.
//!
//! A [`FileId`] is a stable index into the project's file table, assigned in project-relative
//! path order. Diagnostics and collected facts carry a [`FileSpan`] instead of a path string,
//! so a stage never clones paths or layer labels into its results; rendering and reports
//! resolve the handle through the file table exactly once, at the boundary.
//!
//! `FileId` and `FileSpan` deliberately do not appear in JSON reports: rendering resolves
//! them through the file table first. They do derive serde for content-addressed caches whose
//! key pins the whole project file table, which makes the handle assignment reproducible for
//! the lifetime of that cache entry.

use serde::{Deserialize, Serialize};

use crate::Span;

/// Stable index of one source file inside a project file table.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Hash, Ord, PartialOrd, Serialize)]
pub struct FileId(u32);

impl FileId {
    /// Creates a file handle from its table index.
    #[must_use]
    pub const fn new(index: u32) -> Self {
        Self(index)
    }

    /// Table index of the file.
    #[must_use]
    pub const fn index(self) -> u32 {
        self.0
    }
}

/// A byte range inside one file.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Hash, Ord, PartialOrd, Serialize)]
pub struct FileSpan {
    /// File owning the range.
    pub file: FileId,
    /// Byte range inside that file.
    pub span: Span,
}

impl FileSpan {
    /// Creates a span inside a file.
    #[must_use]
    pub const fn new(file: FileId, span: Span) -> Self {
        Self { file, span }
    }

    /// An empty span at `offset` inside `file`.
    #[must_use]
    pub const fn empty(file: FileId, offset: u32) -> Self {
        Self {
            file,
            span: Span::empty(offset),
        }
    }

    /// The same file with a different byte range.
    #[must_use]
    pub const fn with_span(self, span: Span) -> Self {
        Self {
            file: self.file,
            span,
        }
    }

    /// Start byte offset.
    #[must_use]
    pub const fn start(self) -> u32 {
        self.span.start()
    }

    /// End byte offset (exclusive).
    #[must_use]
    pub const fn end(self) -> u32 {
        self.span.end()
    }

    /// Byte span inside the file.
    #[must_use]
    pub const fn span(self) -> Span {
        self.span
    }
}
