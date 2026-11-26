//! The diagnostic type every stage emits.

use tpd_span::{FileId, FileSpan, LineIndex, Name, Span};

use crate::code::Code;
use crate::site::{DiagnosticData, DiagnosticSite, MissingLocalisation, Suggestion};

/// Whether a diagnostic fails a run.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub enum Severity {
    /// The run can continue, but the input is suspicious.
    Warning,
    /// The input is invalid for the stage that reported it.
    Error,
}

impl Severity {
    /// Lowercase label used in rendered diagnostics and JSON reports.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Warning => "warning",
            Self::Error => "error",
        }
    }

    /// True for [`Severity::Error`].
    #[must_use]
    pub const fn is_error(self) -> bool {
        matches!(self, Self::Error)
    }
}

/// One problem found by a compiler stage.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Diagnostic {
    /// Stable code, absent for syntax and operational problems.
    pub code: Option<Code>,
    /// Severity after suppression and promotion policy.
    pub severity: Severity,
    /// Where the problem is.
    pub site: DiagnosticSite,
    /// Human-readable message.
    pub message: String,
    /// Structured repair information; empty when the emitter has none.
    pub data: DiagnosticData,
}

impl Diagnostic {
    /// Creates a diagnostic from its parts.
    #[must_use]
    pub fn new(
        severity: Severity,
        code: impl Into<Option<Code>>,
        site: impl Into<DiagnosticSite>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            code: code.into(),
            severity,
            site: site.into(),
            message: message.into(),
            data: DiagnosticData::default(),
        }
    }

    /// Creates a warning with a stable code.
    #[must_use]
    pub fn warning(
        code: impl Into<Option<Code>>,
        message: impl Into<String>,
        site: impl Into<DiagnosticSite>,
    ) -> Self {
        Self::new(Severity::Warning, code, site, message)
    }

    /// Creates an error with a stable code.
    #[must_use]
    pub fn error(
        code: impl Into<Option<Code>>,
        message: impl Into<String>,
        site: impl Into<DiagnosticSite>,
    ) -> Self {
        Self::new(Severity::Error, code, site, message)
    }

    /// Creates an uncoded warning for a project file.
    #[must_use]
    pub fn uncoded_warning(message: impl Into<String>, site: impl Into<DiagnosticSite>) -> Self {
        Self::new(Severity::Warning, None, site, message)
    }

    /// Creates an error against a standalone source label.
    #[must_use]
    pub fn error_at(
        code: impl Into<Option<Code>>,
        message: impl Into<String>,
        name: &Name,
        span: Span,
    ) -> Self {
        Self::new(
            Severity::Error,
            code,
            DiagnosticSite::named(name, span),
            message,
        )
    }

    /// Creates a warning against a standalone source label.
    #[must_use]
    pub fn warning_at(
        code: impl Into<Option<Code>>,
        message: impl Into<String>,
        name: &Name,
        span: Span,
    ) -> Self {
        Self::new(
            Severity::Warning,
            code,
            DiagnosticSite::named(name, span),
            message,
        )
    }

    /// Creates an uncoded error against a standalone source label.
    #[must_use]
    pub fn uncoded_error_at(message: impl Into<String>, name: &Name, span: Span) -> Self {
        Self::new(
            Severity::Error,
            None,
            DiagnosticSite::named(name, span),
            message,
        )
    }

    /// Creates an uncoded warning against a standalone source label.
    #[must_use]
    pub fn uncoded_warning_at(message: impl Into<String>, name: &Name, span: Span) -> Self {
        Self::new(
            Severity::Warning,
            None,
            DiagnosticSite::named(name, span),
            message,
        )
    }

    /// Attaches a replacement suggestion.
    #[must_use]
    pub fn with_suggestion(mut self, replacement: Name, case_differs: bool) -> Self {
        self.data.suggestion = Some(Suggestion {
            replacement,
            case_differs,
        });
        self
    }

    /// Attaches the localisation key the diagnostic is about.
    #[must_use]
    pub fn with_missing_localisation(mut self, key: Name, languages: Vec<Name>) -> Self {
        self.data.missing_localisation = Some(MissingLocalisation { key, languages });
        self
    }

    /// Stable code, when the emitting stage defines one.
    #[must_use]
    pub const fn code(&self) -> Option<Code> {
        self.code
    }

    /// Severity of the problem.
    #[must_use]
    pub const fn severity(&self) -> Severity {
        self.severity
    }

    /// Where the problem is.
    #[must_use]
    pub const fn site(&self) -> &DiagnosticSite {
        &self.site
    }

    /// Byte range of the problem.
    #[must_use]
    pub const fn span(&self) -> Span {
        self.site.span()
    }

    /// Project file handle, when the diagnostic belongs to one.
    #[must_use]
    pub const fn file(&self) -> Option<FileId> {
        self.site.file()
    }

    /// Project file handle, or `None` for standalone sources.
    #[must_use]
    pub const fn file_span(&self) -> Option<FileSpan> {
        match &self.site {
            DiagnosticSite::File(site) => Some(*site),
            DiagnosticSite::Named { .. } => None,
        }
    }

    /// Standalone source label, when the diagnostic has one.
    #[must_use]
    pub fn name(&self) -> Option<&Name> {
        self.site.name()
    }

    /// Human-readable message.
    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }

    /// Structured repair information.
    #[must_use]
    pub const fn data(&self) -> &DiagnosticData {
        &self.data
    }

    /// True for [`Severity::Error`].
    #[must_use]
    pub const fn is_error(&self) -> bool {
        self.severity.is_error()
    }

    /// Stable key used to order diagnostics deterministically.
    ///
    /// Project files order by table index (assigned in path order), standalone sources by
    /// label. The code label breaks ties, and the message breaks ties between diagnostics
    /// that share both: several checks report different findings at one block span (unknown
    /// fields, for example), and without the message tiebreak their order would follow the
    /// iteration order of a hash map and change between runs.
    #[must_use]
    pub fn sort_key(&self) -> (SiteOrder<'_>, &'static str, &str) {
        let order = match &self.site {
            DiagnosticSite::File(site) => SiteOrder::File(site.file, site.span.start()),
            DiagnosticSite::Named { name, span } => SiteOrder::Named(name.as_str(), span.start()),
        };
        (
            order,
            self.code.map_or("", Code::as_str),
            self.message.as_str(),
        )
    }

    /// Renders the diagnostic as `path:line:column: severity[CODE]: message`.
    #[must_use]
    pub fn render(&self, path: &str, lines: &LineIndex) -> String {
        let position = lines.line_column(self.span().start());
        self.render_at(path, position.line, position.column)
    }

    /// Renders the diagnostic with an explicit one-based position.
    ///
    /// Used for standalone sources, whose text is not part of the project line-index cache.
    #[must_use]
    pub fn render_at(&self, path: &str, line: u32, column: u32) -> String {
        match self.code {
            Some(code) => format!(
                "{}:{}:{}: {}[{}]: {}",
                path,
                line,
                column,
                self.severity.label(),
                code.as_str(),
                self.message
            ),
            None => format!(
                "{}:{}:{}: {}: {}",
                path,
                line,
                column,
                self.severity.label(),
                self.message
            ),
        }
    }
}

/// Ordering key that keeps project files and standalone sources apart.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum SiteOrder<'a> {
    /// A project file, ordered by table index and byte offset.
    File(FileId, u32),
    /// A standalone source, ordered by label and byte offset.
    Named(&'a str, u32),
}

/// Collector for diagnostics.
///
/// Checks and parsers write into a generic sink, so the caller decides whether problems are
/// stored, rendered, counted or discarded (for example during cache warm-up).
pub trait DiagnosticSink {
    /// Records one diagnostic.
    fn push(&mut self, diagnostic: Diagnostic);
}

impl DiagnosticSink for Vec<Diagnostic> {
    fn push(&mut self, diagnostic: Diagnostic) {
        Vec::push(self, diagnostic);
    }
}
