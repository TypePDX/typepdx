//! Diagnostic construction, rendering, ordering and code lookup.

use tpd_diag::suggest::{levenshtein, nearest};
use tpd_diag::{
    Code, Diagnostic, DiagnosticData, DiagnosticSink, DiagnosticSite, Severity, SiteOrder,
};
use tpd_span::{FileId, FileSpan, LineIndex, Name, Span};

fn path() -> Name {
    Name::new("common/national_focus/test.txt")
}

fn named(span: Span) -> DiagnosticSite {
    DiagnosticSite::named(&path(), span)
}

#[test]
fn severity_labels() {
    assert_eq!(Severity::Warning.label(), "warning");
    assert_eq!(Severity::Error.label(), "error");
    assert!(!Severity::Warning.is_error());
    assert!(Severity::Error.is_error());
}

#[test]
fn renders_coded_diagnostics() {
    let index = LineIndex::new("line one\nsecond line\n");
    let diagnostic = Diagnostic::warning(
        Code::UnknownEffect,
        "unknown effect `foo`",
        named(Span::new(9, 15)),
    );
    assert_eq!(
        diagnostic.render(path().as_str(), &index),
        "common/national_focus/test.txt:2:1: warning[TPD1001]: unknown effect `foo`"
    );
}

#[test]
fn renders_uncoded_diagnostics() {
    let index = LineIndex::new("abc");
    let diagnostic = Diagnostic::uncoded_warning("unexpected token", named(Span::new(1, 2)));
    assert_eq!(
        diagnostic.render(path().as_str(), &index),
        "common/national_focus/test.txt:1:2: warning: unexpected token"
    );
}

#[test]
fn accessors_expose_the_payload() {
    let site = FileSpan::new(FileId::new(7), Span::new(2, 4));
    let diagnostic = Diagnostic::error(Code::ExpectedNumber, "bad number", site)
        .with_suggestion(Name::new("42"), false);
    assert_eq!(diagnostic.code(), Some(Code::ExpectedNumber));
    assert_eq!(diagnostic.severity(), Severity::Error);
    assert_eq!(diagnostic.file(), Some(FileId::new(7)));
    assert_eq!(diagnostic.file_span(), Some(site));
    assert_eq!(diagnostic.span(), Span::new(2, 4));
    assert_eq!(diagnostic.message(), "bad number");
    assert_eq!(
        diagnostic
            .data()
            .suggestion
            .as_ref()
            .map(|value| value.replacement.as_str()),
        Some("42")
    );
    assert!(DiagnosticData::default().is_empty());
}

#[test]
fn named_sites_carry_their_own_label() {
    let diagnostic = Diagnostic::error_at(
        Code::InvalidBody,
        "invalid body",
        &Name::new("fixture.tpd"),
        Span::new(0, 3),
    );
    assert_eq!(diagnostic.name().map(Name::as_str), Some("fixture.tpd"));
    assert_eq!(diagnostic.file(), None);
    assert_eq!(diagnostic.file_span(), None);
}

#[test]
fn sort_keys_order_files_before_named_sources() {
    let a = Diagnostic::warning(
        Code::UnknownTrigger,
        "b",
        FileSpan::new(FileId::new(1), Span::new(5, 6)),
    );
    let b = Diagnostic::warning(
        Code::UnknownEffect,
        "a",
        FileSpan::new(FileId::new(1), Span::new(5, 6)),
    );
    let c = Diagnostic::warning(
        Code::UnknownEffect,
        "c",
        FileSpan::new(FileId::new(2), Span::new(0, 1)),
    );
    let mut diagnostics = [a, b, c];
    diagnostics.sort_by(|left, right| left.sort_key().cmp(&right.sort_key()));
    assert_eq!(diagnostics[0].code(), Some(Code::UnknownEffect));
    assert_eq!(diagnostics[1].code(), Some(Code::UnknownTrigger));
    assert_eq!(diagnostics[2].file(), Some(FileId::new(2)));
    assert_eq!(
        diagnostics[0].sort_key().0,
        SiteOrder::File(FileId::new(1), 5)
    );
}

#[test]
fn sort_keys_break_same_site_ties_by_message() {
    let site = FileSpan::new(FileId::new(1), Span::new(5, 6));
    let later = Diagnostic::warning(Code::UnknownField, "z field", site);
    let earlier = Diagnostic::warning(Code::UnknownField, "a field", site);
    let mut diagnostics = [later, earlier];
    diagnostics.sort_by(|left, right| left.sort_key().cmp(&right.sort_key()));
    assert_eq!(diagnostics[0].message(), "a field");
    assert_eq!(diagnostics[1].message(), "z field");
}

#[test]
fn every_code_round_trips_through_its_label() {
    for code in Code::ALL {
        assert_eq!(Code::from_label(code.as_str()), Some(*code));
    }
    assert_eq!(Code::from_label("tpd1001"), Some(Code::UnknownEffect));
    assert_eq!(Code::from_label("TPD9999"), None);
}

#[test]
fn vec_implements_the_sink() {
    let mut sink: Vec<Diagnostic> = Vec::new();
    DiagnosticSink::push(
        &mut sink,
        Diagnostic::warning(Code::UnknownEffect, "x", named(Span::new(0, 1))),
    );
    assert_eq!(sink.len(), 1);
}

#[test]
fn suggestions_use_a_bounded_edit_distance() {
    assert_eq!(levenshtein("effect", "efect"), 1);
    assert_eq!(nearest(["effect", "trigger"], "efect"), Some("effect"));
    assert_eq!(nearest(["effect", "trigger"], "completely_different"), None);
}
