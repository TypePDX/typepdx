use std::collections::BTreeMap;

use tpd_config::Schema;
use tpd_diag::{Code, Diagnostic};
use tpd_index::ContentDb;
use tpd_span::{Name, Span};

use crate::ast::CopyDef;
use crate::body::Body;

use super::Symbols;

/// Typed reference kinds accepted after `@`.
const REFERENCE_KINDS: &[&str] = &[
    "focus",
    "focus_tree",
    "idea",
    "event",
    "character",
    "technology",
    "decision",
    "state",
    "dynamic_modifier",
    "game_rule",
    "country_tag",
    "gfx",
];

/// Resolves `@copy(...)` and typed `@kind(target)` references inside raw bodies.
pub(crate) struct Resolver<'a> {
    index: &'a ContentDb,
    schema: &'a Schema,
    symbols: &'a Symbols,
    copies: BTreeMap<Name, CopyDef>,
}

impl<'a> Resolver<'a> {
    /// Builds the resolver from the collected source.
    pub(crate) fn new(
        index: &'a ContentDb,
        schema: &'a Schema,
        symbols: &'a Symbols,
        copies: &[CopyDef],
    ) -> Self {
        Self {
            index,
            schema,
            symbols,
            copies: copies
                .iter()
                .map(|copy| (copy.name.clone(), copy.clone()))
                .collect(),
        }
    }

    /// Resolves one parsed body, reporting unknown copies and references.
    pub(crate) fn resolve_body(
        &self,
        body: &Body,
        path: &Name,
        span: Span,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> String {
        let mut stack = Vec::new();
        self.resolve_text(body.text(), path, span, &mut stack, diagnostics)
    }

    /// Resolves references inside an already-normalised body fragment.
    pub(crate) fn resolve_fragment(
        &self,
        text: &str,
        path: &Name,
        span: Span,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> String {
        let mut stack = Vec::new();
        self.resolve_text(text, path, span, &mut stack, diagnostics)
    }

    /// Parsed body of a `copy` declaration.
    pub(crate) fn copy_body(&self, name: &Name) -> Option<&Body> {
        self.copies.get(name).map(|copy| &copy.body)
    }

    fn resolve_text(
        &self,
        text: &str,
        path: &Name,
        span: Span,
        stack: &mut Vec<Name>,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> String {
        let mut out = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(at) = rest.find('@') {
            out.push_str(&rest[..at]);
            let after = &rest[at + 1..];
            let Some((kind, argument, consumed)) = parse_reference(after) else {
                out.push('@');
                rest = after;
                continue;
            };
            let original = &after[..consumed];
            if kind == "copy" {
                let target = Name::new(argument.trim());
                if argument.contains('$')
                    || argument.contains('@')
                    || argument.contains('[')
                    || target.is_empty()
                {
                    out.push('@');
                    out.push_str(original);
                    rest = &after[consumed..];
                    continue;
                }
                out.push_str(&self.expand_copy(&target, path, span, stack, diagnostics));
                rest = &after[consumed..];
                continue;
            }
            if !REFERENCE_KINDS.contains(&kind) && !self.schema.types.contains_key(kind) {
                out.push('@');
                out.push_str(original);
                rest = &after[consumed..];
                continue;
            }
            let target = Name::new(argument.trim());
            if target.is_empty()
                || target.as_str().contains('$')
                || target.as_str().contains('@')
                || target.as_str().contains('[')
            {
                out.push('@');
                out.push_str(original);
                rest = &after[consumed..];
                continue;
            }
            if self.reference_exists(kind, &target) {
                out.push_str(target.as_str());
            } else {
                let suggestion = self.suggestion(kind, &target);
                diagnostics.push(Diagnostic::error_at(
                    Code::UnknownTypedReference,
                    format!("unknown {kind} reference `{target}`{suggestion}"),
                    path,
                    span,
                ));
            }
            rest = &after[consumed..];
        }
        out.push_str(rest);
        out
    }

    fn expand_copy(
        &self,
        target: &Name,
        path: &Name,
        span: Span,
        stack: &mut Vec<Name>,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> String {
        let Some(copy) = self.copies.get(target) else {
            let suggestion =
                tpd_diag::suggest::nearest(self.copies.keys().map(Name::as_str), target.as_str())
                    .map(|candidate| format!("; did you mean `{candidate}`?"))
                    .unwrap_or_default();
            diagnostics.push(Diagnostic::error_at(
                Code::UnknownCopy,
                format!("unknown copy `{target}`{suggestion}"),
                path,
                span,
            ));
            return String::new();
        };
        if stack.contains(target) {
            diagnostics.push(Diagnostic::error_at(
                Code::UnknownCopy,
                format!("copy cycle involving `{target}`"),
                path,
                span,
            ));
            return String::new();
        }
        stack.push(target.clone());
        let body = copy.body.text();
        let expanded = self.resolve_text(body, path, span, stack, diagnostics);
        stack.pop();
        expanded
    }

    fn reference_exists(&self, kind: &str, target: &Name) -> bool {
        if self.symbols.candidates(kind).contains(&target) {
            return true;
        }
        if self
            .index
            .symbols_of(kind)
            .is_some_and(|definitions| definitions.contains_key(target.as_str()))
        {
            return true;
        }
        let index_types: &[&str] = match kind {
            "state" => &["state"],
            "dynamic_modifier" => &["dynamic_modifier"],
            "country_tag" => &["country_tag_file"],
            "gfx" => &["gfx"],
            "game_rule" => &["game_rule"],
            "focus" => &["focus", "shared_focus"],
            "focus_tree" => &["focus_tree"],
            "idea" => &["idea"],
            "event" => &["event"],
            "character" => &["character"],
            "technology" => &["technology"],
            "decision" => &["decision"],
            _ => &[],
        };
        index_types.iter().any(|index_type| {
            self.index
                .symbols_of(index_type)
                .is_some_and(|definitions| definitions.contains_key(target.as_str()))
        })
    }

    fn suggestion(&self, kind: &str, target: &Name) -> String {
        let mut candidates: Vec<&str> = self
            .symbols
            .candidates(kind)
            .iter()
            .map(|name| name.as_str())
            .collect();
        candidates.extend(index_candidates(self.index, kind));
        tpd_diag::suggest::nearest(candidates, target.as_str())
            .map(|candidate| format!("; did you mean `{candidate}`?"))
            .unwrap_or_default()
    }
}

fn index_candidates<'a>(index: &'a ContentDb, kind: &str) -> impl Iterator<Item = &'a str> {
    let index_type = match kind {
        "state" => "state",
        "dynamic_modifier" => "dynamic_modifier",
        "country_tag" => "country_tag_file",
        "gfx" => "gfx",
        "game_rule" => "game_rule",
        "focus" => "focus",
        "focus_tree" => "focus_tree",
        "idea" => "idea",
        "event" => "event",
        "character" => "character",
        "technology" => "technology",
        "decision" => "decision",
        _ => kind,
    };
    index
        .symbols_of(index_type)
        .into_iter()
        .flat_map(|definitions| definitions.keys())
        .map(Name::as_str)
}

/// The copy target when the whole text is one `@copy(...)` reference.
pub(crate) fn copy_reference(text: &str) -> Option<Name> {
    let trimmed = text.trim();
    let after = trimmed.strip_prefix('@')?;
    let (kind, argument, consumed) = parse_reference(after)?;
    if kind != "copy" || consumed != after.len() {
        return None;
    }
    let target = Name::new(argument.trim());
    if argument.contains('$')
        || argument.contains('@')
        || argument.contains('[')
        || target.is_empty()
    {
        return None;
    }
    Some(target)
}

fn parse_reference(after: &str) -> Option<(&str, &str, usize)> {
    let kind_len = after
        .chars()
        .take_while(|character| character.is_ascii_alphanumeric() || *character == '_')
        .map(char::len_utf8)
        .sum::<usize>();
    if kind_len == 0 || after.as_bytes().get(kind_len) != Some(&b'(') {
        return None;
    }
    let kind = &after[..kind_len];
    let rest = &after[kind_len + 1..];
    let close = rest.find(')')?;
    let argument = &rest[..close];
    if argument.contains('\n') {
        return None;
    }
    Some((kind, argument, kind_len + 1 + close + 1))
}
