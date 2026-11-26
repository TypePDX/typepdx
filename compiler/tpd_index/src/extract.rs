//! The extractor interface used by the indexer.
//!
//! An extractor claims project-relative paths and turns one parsed file into definitions in
//! a [`ContentDb`]. The indexer reads and parses each selected file once and hands the same
//! tree to every matching extractor, so extractors never touch the filesystem or re-parse.

use tpd_span::{FileId, Name};
use tpd_syntax::Parse;

use crate::{ContentDb, IndexError};

/// Context for one file handled by an extractor.
pub struct ExtractContext<'a> {
    /// Handle of the file being indexed.
    pub file: FileId,
    /// Project-relative path with forward slashes.
    pub relative: &'a Name,
    /// Syntax tree of the file, parsed by the indexer.
    pub parse: &'a Parse,
    /// Database receiving definitions.
    pub database: &'a mut ContentDb,
}

/// One content extractor.
pub trait Extractor {
    /// Whether this extractor handles the project-relative path.
    fn matches(&self, relative: &str) -> bool;

    /// Extracts definitions from the parsed file.
    ///
    /// # Errors
    ///
    /// Fails when the file cannot be interpreted as the extractor's format.
    fn extract(&self, context: &mut ExtractContext<'_>) -> Result<(), IndexError>;

    /// Whether files this extractor claims are PDX script.
    ///
    /// Only script files contribute to the syntax-error statistics: localisation, gfx and
    /// complex-enum scans also parse resource files that are not script.
    fn is_script_source(&self) -> bool {
        true
    }
}
