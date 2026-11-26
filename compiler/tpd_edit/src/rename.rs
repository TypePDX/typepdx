//! Cross-project rename planning.
//!
//! A rename plan contains byte-level edits for one definition and the references the editor
//! recognises for its kind. The scan is conservative: only definition sites reported by the
//! content index and statement shapes with a well-known meaning are edited; other occurrences
//! of the same text are counted as skipped. Nothing is written in place: [`apply_rename`]
//! produces overlay copies under a caller-provided directory.

use std::collections::{BTreeMap, HashSet};
use std::path::Path;

use serde::{Deserialize, Serialize};
use tpd_index::ContentDb;
use tpd_project::Project;
use tpd_span::{Name, Span};
use tpd_syntax::{AstNode, SourceFile, Statement, Value, parse_pdx};

use crate::error::EditError;

/// Content kind being renamed.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RenameKind {
    /// Focus id.
    Focus,
    /// Idea id.
    Idea,
    /// Event id.
    Event,
    /// Character id.
    Character,
    /// Technology id.
    Technology,
    /// Decision id.
    Decision,
    /// Country/global flag name.
    Flag,
    /// Localisation key.
    LocKey,
}

impl RenameKind {
    /// Index type providing the definitions, when the kind is indexed.
    #[must_use]
    pub const fn index_type(self) -> Option<&'static str> {
        match self {
            Self::Focus => Some("focus"),
            Self::Idea => Some("idea"),
            Self::Event => Some("event"),
            Self::Character => Some("character"),
            Self::Technology => Some("technology"),
            Self::Decision => Some("decision"),
            Self::Flag => None,
            Self::LocKey => None,
        }
    }

    /// Statement keys whose atom values reference this kind.
    fn reference_keys(self) -> &'static [&'static str] {
        match self {
            Self::Focus => &[
                "has_completed_focus",
                "complete_national_focus",
                "uncomplete_national_focus",
                "relative_position_id",
            ],
            Self::Idea => &[
                "add_ideas",
                "remove_ideas",
                "has_idea",
                "add_timed_idea",
                "has_timed_idea",
            ],
            Self::Event => &[
                "event",
                "country_event",
                "state_event",
                "news_event",
                "unit_leader_event",
                "operative_leader_event",
            ],
            Self::Character => &["character", "recruit_character", "has_character"],
            Self::Technology => &["has_technology", "set_technology"],
            Self::Decision => &[
                "complete_decision",
                "activate_decision",
                "is_decision_active",
                "has_decision",
            ],
            Self::Flag | Self::LocKey => &[],
        }
    }
}

/// Role of one edit.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RenameRole {
    /// The definition site.
    Definition,
    /// A reference to the definition.
    Reference,
}

/// One byte-level edit.
#[derive(Debug, Clone, Eq, PartialEq, Serialize, Deserialize)]
pub struct RenameEdit {
    /// Project-relative file.
    pub file: Name,
    /// Byte span to replace.
    pub span: Span,
    /// Replacement text.
    pub replacement: String,
    /// Definition or reference.
    pub role: RenameRole,
}

/// Planned rename.
#[derive(Debug, Clone, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct RenamePlan {
    /// Edits, sorted by file and offset.
    pub edits: Vec<RenameEdit>,
    /// Number of edits on definition sites.
    pub definitions: usize,
    /// Number of edits on reference sites.
    pub references: usize,
    /// Occurrences of the old name in unrecognised contexts.
    pub skipped: usize,
    /// Old name.
    pub old: Name,
    /// New name.
    pub new: Name,
}

impl RenamePlan {
    /// Pretty JSON.
    ///
    /// # Errors
    ///
    /// Returns the serialisation error.
    pub fn to_json_pretty(&self) -> serde_json::Result<String> {
        serde_json::to_string_pretty(self)
    }
}

/// Plans a rename without modifying anything.
///
/// # Errors
///
/// Fails when the old name is not defined, the new name collides with existing content, or a
/// project file cannot be read.
pub fn plan_rename(
    project: &Project,
    index: &ContentDb,
    kind: RenameKind,
    old: &Name,
    new: &Name,
) -> Result<RenamePlan, EditError> {
    if old == new {
        return Err(EditError::Message(
            "old and new names are identical".to_owned(),
        ));
    }
    let mut definition_starts: HashSet<(tpd_span::FileId, u32)> = HashSet::new();
    if let Some(index_type) = kind.index_type() {
        let Some(definitions) = index.symbols_of(index_type) else {
            return Err(EditError::RenameTargetNotFound {
                name: old.to_string(),
            });
        };
        if !definitions.contains_key(old.as_str()) {
            return Err(EditError::RenameTargetNotFound {
                name: old.to_string(),
            });
        }
        if definitions.contains_key(new.as_str()) {
            return Err(EditError::RenameConflict {
                name: new.to_string(),
            });
        }
        if let Some(locations) = definitions.get(old.as_str()) {
            for location in locations {
                definition_starts.insert((location.site.file, location.site.span.start()));
            }
        }
    }
    let mut plan = RenamePlan {
        old: old.clone(),
        new: new.clone(),
        ..RenamePlan::default()
    };
    let mut seen: HashSet<(tpd_span::FileId, u32, u32)> = HashSet::new();
    if kind == RenameKind::LocKey {
        if index.localisation_locations.contains_key(new.as_str()) {
            return Err(EditError::RenameConflict {
                name: new.to_string(),
            });
        }
        let Some(locations) = index.localisation_locations.get(old.as_str()) else {
            return Err(EditError::RenameTargetNotFound {
                name: old.to_string(),
            });
        };
        for location in locations {
            let Some(entry) = project.files().get(location.site.file) else {
                continue;
            };
            let key = (
                location.site.file,
                location.site.span.start(),
                location.site.span.end(),
            );
            if seen.insert(key) {
                plan.definitions = plan.definitions.saturating_add(1);
                plan.edits.push(RenameEdit {
                    file: entry.relative.clone(),
                    span: location.site.span,
                    replacement: new.to_string(),
                    role: RenameRole::Definition,
                });
            }
        }
    }
    for file in project.files().files() {
        let relative = &file.relative;
        if !relative.as_str().ends_with(".txt") {
            continue;
        }
        let bytes = std::fs::read(&file.path).map_err(|source| EditError::Io {
            path: file.path.clone(),
            source,
        })?;
        let parse = parse_pdx(&bytes);
        let Some(source) = SourceFile::cast(parse.syntax()) else {
            continue;
        };
        let mut scan = Scan {
            kind,
            old,
            file_id: file.id,
            file: relative.clone(),
            definitions: &definition_starts,
            plan: &mut plan,
            seen: &mut seen,
        };
        for statement in source.statements() {
            scan.statement(&statement);
        }
    }
    plan.edits.sort_by(|left, right| {
        left.file
            .as_str()
            .cmp(right.file.as_str())
            .then_with(|| left.span.start().cmp(&right.span.start()))
    });
    Ok(plan)
}

struct Scan<'a> {
    kind: RenameKind,
    old: &'a Name,
    file_id: tpd_span::FileId,
    file: Name,
    definitions: &'a HashSet<(tpd_span::FileId, u32)>,
    plan: &'a mut RenamePlan,
    seen: &'a mut HashSet<(tpd_span::FileId, u32, u32)>,
}

impl Scan<'_> {
    fn statement(&mut self, statement: &Statement) {
        let start = u32::from(statement.syntax().text_range().start());
        if self.definitions.contains(&(self.file_id, start)) {
            if let Some(span) = definition_name_span(statement) {
                self.push(span, RenameRole::Definition);
            }
        } else {
            for span in reference_spans(statement, self.kind, self.old) {
                self.push(span, RenameRole::Reference);
            }
            if let Some(value) = statement.value() {
                let text = tpd_hir_clean(&value.text());
                if text == *self.old && reference_spans(statement, self.kind, self.old).is_empty() {
                    self.plan.skipped = self.plan.skipped.saturating_add(1);
                }
            }
        }
        if let Some(block) = statement.block() {
            for child in block.statements() {
                self.statement(&child);
            }
        }
    }

    fn push(&mut self, span: Span, role: RenameRole) {
        let key = (self.file_id, span.start(), span.end());
        if !self.seen.insert(key) {
            return;
        }
        if role == RenameRole::Definition {
            self.plan.definitions = self.plan.definitions.saturating_add(1);
        } else {
            self.plan.references = self.plan.references.saturating_add(1);
        }
        self.plan.edits.push(RenameEdit {
            file: self.file.clone(),
            span,
            replacement: self.plan.new.to_string(),
            role,
        });
    }
}

fn definition_name_span(statement: &Statement) -> Option<Span> {
    if let Some(block) = statement.block()
        && let Some(field) = block.statements().find(|child| child.key_is("id"))
        && let Some(value) = field.value()
    {
        return Some(atom_span(&value));
    }
    statement.key_token().map(|token| token_span(&token))
}

fn token_span(token: &tpd_syntax::SyntaxToken) -> Span {
    let range = token.text_range();
    Span::new(
        u32::from(range.start()) as usize,
        u32::from(range.end()) as usize,
    )
}

fn reference_spans(statement: &Statement, kind: RenameKind, old: &Name) -> Vec<Span> {
    let key = statement.key_token().map(|token| token.text().to_owned());
    let Some(key) = key else {
        return Vec::new();
    };
    let mut spans = Vec::new();
    if key == "prerequisite"
        && let Some(block) = statement.block()
    {
        for child in block.statements() {
            let is_focus = child
                .key_token()
                .is_some_and(|token| token.text() == "focus" || token.text() == "shared_focus");
            if is_focus
                && let Some(value) = child.value()
                && tpd_hir_clean(&value.text()) == *old
            {
                spans.push(atom_span(&value));
            }
        }
        return spans;
    }
    if kind == RenameKind::LocKey {
        let is_loc_field = matches!(
            key.as_str(),
            "title"
                | "desc"
                | "name"
                | "text"
                | "tooltip"
                | "localization_key"
                | "localisation"
                | "custom_tt"
                | "trigger_tooltip"
        );
        if is_loc_field
            && let Some(value) = statement.value()
            && tpd_hir_clean(&value.text()) == *old
        {
            spans.push(atom_span(&value));
        }
        return spans;
    }
    if kind == RenameKind::Flag {
        let is_flag_key = (key.starts_with("set_")
            || key.starts_with("has_")
            || key.starts_with("clr_")
            || key.starts_with("add_")
            || key.starts_with("remove_"))
            && key.contains("flag");
        if is_flag_key
            && let Some(value) = statement.value()
            && tpd_hir_clean(&value.text()) == *old
        {
            spans.push(atom_span(&value));
        }
        return spans;
    }
    if !kind.reference_keys().contains(&key.as_str()) {
        return spans;
    }
    if let Some(value) = statement.value() {
        if tpd_hir_clean(&value.text()) == *old {
            spans.push(atom_span(&value));
        }
    } else if let Some(block) = statement.block() {
        for child in block.statements() {
            if let Some(key) = child.key_token()
                && key.text() == old.as_str()
                && matches!(kind, RenameKind::Technology)
            {
                spans.push(token_span(&key));
            }
        }
    }
    spans
}

fn tpd_hir_clean(raw: &str) -> Name {
    let trimmed = raw.trim();
    let unquoted = trimmed
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or(trimmed);
    Name::new(unquoted.trim())
}

fn atom_span(value: &Value) -> Span {
    value
        .atom_token()
        .map_or_else(|| text_span(value.syntax()), |token| token_span(&token))
}

fn text_span(node: &tpd_syntax::SyntaxNode) -> Span {
    let range = node.text_range();
    Span::new(
        u32::from(range.start()) as usize,
        u32::from(range.end()) as usize,
    )
}

/// Applies a plan, writing modified copies under `out_dir`; never touches the source files.
///
/// # Errors
///
/// Fails when a project file cannot be read or an output file cannot be written.
pub fn apply_rename(
    project: &Project,
    plan: &RenamePlan,
    out_dir: &Path,
) -> Result<Vec<Name>, EditError> {
    let mut by_file: BTreeMap<Name, Vec<&RenameEdit>> = BTreeMap::new();
    for edit in &plan.edits {
        by_file.entry(edit.file.clone()).or_default().push(edit);
    }
    let mut written = Vec::new();
    for (file, edits) in by_file {
        let Some(source_file) = project
            .overlay
            .effective_files()
            .iter()
            .find(|candidate| candidate.relative == file)
        else {
            continue;
        };
        let bytes = std::fs::read(&source_file.path).map_err(|source| EditError::Io {
            path: source_file.path.clone(),
            source,
        })?;
        let mut text = tpd_span::SourceText::decode(&bytes).text().to_owned();
        let mut sorted = edits;
        sorted.sort_by_key(|edit| std::cmp::Reverse(edit.span.start()));
        for edit in sorted {
            let start = usize::try_from(edit.span.start())
                .unwrap_or(0)
                .min(text.len());
            let end = usize::try_from(edit.span.end())
                .unwrap_or(start)
                .min(text.len());
            if start <= end {
                text.replace_range(start..end, &edit.replacement);
            }
        }
        let target = out_dir.join(file.as_str());
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|source| EditError::Write {
                path: parent.to_path_buf(),
                source,
            })?;
        }
        std::fs::write(&target, text).map_err(|source| EditError::Write {
            path: target.clone(),
            source,
        })?;
        written.push(file);
    }
    Ok(written)
}
