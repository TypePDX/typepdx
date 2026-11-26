//! Byte reading behind an injectable interface.
//!
//! Project discovery always touches the filesystem, but compiler stages receive a
//! [`FileReader`] so tests can count reads and so analysis crates never depend on `std::fs`
//! directly.

use std::path::Path;

/// Reads project files.
pub trait FileReader {
    /// Reads one file.
    ///
    /// # Errors
    ///
    /// Returns the underlying I/O error when the file cannot be read.
    fn read(&self, path: &Path) -> std::io::Result<Vec<u8>>;
}

/// Reader backed by the operating system.
#[derive(Debug, Clone, Copy, Default)]
pub struct RealFiles;

impl FileReader for RealFiles {
    fn read(&self, path: &Path) -> std::io::Result<Vec<u8>> {
        std::fs::read(path)
    }
}
