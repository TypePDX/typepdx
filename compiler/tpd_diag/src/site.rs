//! Where a diagnostic points and the structured payload that repairs it.
//!
//! A site is either a byte range in a file of the loaded project or a byte range in a
//! standalone source (a `.tpd` file compiled on its own). Carrying the distinction in the
//! type system keeps project-file diagnostics on `FileSpan` handles while the language front
//! end, which never owns a project file table, still shares the same diagnostic type.

use tpd_span::{FileId, FileSpan, Name, Span};

/// Location a diagnostic points at.
#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub enum DiagnosticSite {
    /// A byte range in a project file.
    File(FileSpan),
    /// A byte range in a standalone source identified by a caller-supplied label.
    Named {
        /// Label the caller prints instead of a project-relative path.
        name: Name,
        /// Byte range in that source.
        span: Span,
    },
}

impl DiagnosticSite {
    /// Creates a site for a standalone source.
    #[must_use]
    pub fn named(name: &Name, span: Span) -> Self {
        Self::Named {
            name: name.clone(),
            span,
        }
    }

    /// Byte range of the site.
    #[must_use]
    pub const fn span(&self) -> Span {
        match self {
            Self::File(site) => site.span,
            Self::Named { span, .. } => *span,
        }
    }

    /// Project file handle, when the site belongs to one.
    #[must_use]
    pub const fn file(&self) -> Option<FileId> {
        match self {
            Self::File(site) => Some(site.file),
            Self::Named { .. } => None,
        }
    }

    /// Standalone source label, when the site has one.
    #[must_use]
    pub fn name(&self) -> Option<&Name> {
        match self {
            Self::File(_) => None,
            Self::Named { name, .. } => Some(name),
        }
    }
}

impl From<FileSpan> for DiagnosticSite {
    fn from(site: FileSpan) -> Self {
        Self::File(site)
    }
}

/// Repair information attached to a diagnostic.
///
/// Fields are independent: an undefined localisation key can carry both the key to declare
/// and a case-corrected existing key, and each fixer consumes the field it understands
/// instead of re-parsing the message.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct DiagnosticData {
    /// Replacement that resolves the diagnostic.
    pub suggestion: Option<Suggestion>,
    /// Localisation key that the reported languages do not define.
    pub missing_localisation: Option<MissingLocalisation>,
}

impl DiagnosticData {
    /// True when no field is populated.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.suggestion.is_none() && self.missing_localisation.is_none()
    }
}

/// Replacement text that resolves a diagnostic.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Suggestion {
    /// Text to write over the diagnostic span.
    pub replacement: Name,
    /// True when the replacement only corrects the identifier case.
    pub case_differs: bool,
}

/// Localisation key that a language does not define.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MissingLocalisation {
    /// Missing key.
    pub key: Name,
    /// Languages the key is missing from; empty means every language.
    pub languages: Vec<Name>,
}
