//! Content extractors: schema-driven definitions plus localisation, gfx and script extras.

use tpd_config::Schema;
use tpd_config::TypeDef;
use tpd_config::cwt::unquote;
use tpd_span::{FileId, FileSpan, Name, Span};
use tpd_syntax::{AstNode, SourceFile, Statement, SyntaxNode};

use crate::data::{
    ADVISOR_IDEA_TYPE, BLOCK_CONTENT_TYPES, EVENT_NAMESPACE_TYPE, FILE_STEM_TYPES, GFX_TYPE,
    LOCALISATION_TYPE,
};
use crate::extract::{ExtractContext, Extractor};
use crate::{ContentDb, IndexError, SymbolLoc};

/// Selects script files by content type and records definitions.
pub struct SchemaExtractor<'a> {
    rules: Vec<TypeRule<'a>>,
    event_namespace: Name,
    advisor_idea: Name,
}

impl<'a> SchemaExtractor<'a> {
    /// Builds the extractor from the schema's definition rules.
    #[must_use]
    pub fn new(schema: &'a Schema) -> Self {
        let rules = schema
            .types
            .iter()
            .filter_map(|(name, definition)| TypeRule::new(name, definition))
            .collect();
        Self {
            rules,
            event_namespace: Name::new(EVENT_NAMESPACE_TYPE),
            advisor_idea: Name::new(ADVISOR_IDEA_TYPE),
        }
    }

    /// Number of supported definition rules.
    #[must_use]
    pub fn rule_count(&self) -> usize {
        self.rules.len()
    }
}

impl Extractor for SchemaExtractor<'_> {
    fn matches(&self, relative: &str) -> bool {
        relative.ends_with(".txt") && self.rules.iter().any(|rule| rule.matches(relative))
    }

    fn extract(&self, context: &mut ExtractContext<'_>) -> Result<(), IndexError> {
        let parse = context.parse;
        let Some(source) = SourceFile::cast(parse.syntax()) else {
            return Ok(());
        };
        let top_level: Vec<SyntaxNode> = source.elements().collect();
        extract_declared_namespaces(
            context.database,
            &self.event_namespace,
            &top_level,
            context.file,
        );
        let matching: Vec<&TypeRule> = self
            .rules
            .iter()
            .filter(|rule| rule.matches(context.relative.as_str()))
            .collect();
        for rule in matching {
            if rule.definition.type_per_file && FILE_STEM_TYPES.contains(&rule.name.as_str()) {
                if let Some(stem) = file_stem(context.relative.as_str()) {
                    context.database.record(
                        rule.name,
                        Name::new(stem),
                        SymbolLoc {
                            site: FileSpan::new(
                                context.file,
                                Span::new(0, context.parse.text().len()),
                            ),
                        },
                        rule.definition.unique,
                    );
                }
                continue;
            }
            extract_type(context.database, rule, &top_level, context.file);
        }
        if context.relative.as_str().starts_with("common/characters/") {
            extract_advisor_idea_tokens(
                context.database,
                &self.advisor_idea,
                &top_level,
                context.file,
            );
        }
        Ok(())
    }
}

/// File stem of a project-relative script path (`history/units/AFA_1936.txt` -> `AFA_1936`).
fn file_stem(relative: &str) -> Option<&str> {
    let name = relative.rsplit('/').next()?;
    let stem = name.strip_suffix(".txt")?;
    (!stem.is_empty()).then_some(stem)
}

/// One schema definition rule, precomputed for path matching.
struct TypeRule<'a> {
    name: &'a Name,
    definition: &'a TypeDef,
    directory: String,
}

impl<'a> TypeRule<'a> {
    fn new(name: &'a Name, definition: &'a TypeDef) -> Option<Self> {
        let directory = type_directory(definition)?;
        Some(Self {
            name,
            definition,
            directory,
        })
    }

    fn matches(&self, file: &str) -> bool {
        let Some(file_name) = file.rsplit('/').next() else {
            return false;
        };
        let parent = file.rsplit_once('/').map_or("", |(parent, _)| parent);
        if let Some(expected_file) = &self.definition.path_file {
            return file_name == expected_file.as_str() && parent == self.directory;
        }
        if let Some(extension) = &self.definition.path_extension {
            return file.starts_with(&format!("{}/", self.directory))
                && file.ends_with(extension.as_str());
        }
        if self.definition.path_strict {
            parent == self.directory
        } else {
            file.starts_with(&format!("{}/", self.directory))
        }
    }
}

/// Directory a content type scans, relative to the project roots.
fn type_directory(definition: &TypeDef) -> Option<String> {
    let path = definition.path.trim();
    if path.is_empty() {
        return None;
    }
    let relative = path.strip_prefix("game/").unwrap_or(path);
    let relative = relative.trim_matches('/').replace('\\', "/");
    if relative.is_empty() {
        None
    } else {
        Some(relative)
    }
}

/// Whether a schema type has a supported extraction rule.
#[must_use]
pub(crate) fn supports_type(definition: &TypeDef) -> bool {
    type_directory(definition).is_some()
}

fn extract_type(
    database: &mut ContentDb,
    rule: &TypeRule<'_>,
    top_level: &[SyntaxNode],
    file: FileId,
) {
    let mut candidates: Vec<SyntaxNode> = top_level.to_vec();
    for key in &rule.definition.skip_root_keys {
        candidates = descend(candidates, key.as_str());
    }
    let mut filters: Vec<Vec<Name>> = Vec::new();
    for subtype in &rule.definition.subtypes {
        if !subtype.type_key_filter.is_empty() && !filters.contains(&subtype.type_key_filter) {
            filters.push(subtype.type_key_filter.clone());
        }
    }
    if filters.is_empty() {
        filters.push(rule.definition.type_key_filter.clone());
    }
    for filter in &filters {
        for candidate in &candidates {
            let Some(statement) = Statement::cast(candidate.clone()) else {
                continue;
            };
            // CWTools script constants (`@name = value`) are values, not content
            // definitions. Recording them would make them look like scripted effects.
            if statement
                .key_token()
                .is_some_and(|key| key.text().starts_with('@'))
            {
                continue;
            }
            if !filter.is_empty() {
                let Some(key) = statement.key_token() else {
                    continue;
                };
                let accepted = filter
                    .iter()
                    .any(|accepted| accepted.as_str() == key.text());
                if !accepted {
                    continue;
                }
            }
            let Some(name) = definition_name(&statement, rule.definition) else {
                continue;
            };
            if rule.definition.name_field.is_none()
                && statement.block().is_none()
                && BLOCK_CONTENT_TYPES.contains(&rule.name.as_str())
            {
                continue;
            }
            if let Some(prefix) = &rule.definition.starts_with
                && !name.as_str().starts_with(prefix.as_str())
            {
                continue;
            }
            database.record(
                rule.name,
                name,
                SymbolLoc {
                    site: FileSpan::new(file, text_span(statement.syntax())),
                },
                rule.definition.unique,
            );
        }
    }
}

fn descend(candidates: Vec<SyntaxNode>, key: &str) -> Vec<SyntaxNode> {
    let mut output = Vec::new();
    for candidate in candidates {
        let Some(statement) = Statement::cast(candidate) else {
            continue;
        };
        let matches = key == "any" || statement.key_is(key);
        if matches && let Some(block) = statement.block() {
            output.extend(block.elements());
        }
    }
    output
}

fn definition_name(statement: &Statement, definition: &TypeDef) -> Option<Name> {
    match &definition.name_field {
        Some(field) => {
            let block = statement.block()?;
            let name = block
                .statements()
                .find(|statement| {
                    statement
                        .key_token()
                        .is_some_and(|key| key.text() == field.as_str())
                })
                .and_then(|statement| statement.value())
                .map(|value| clean_name(&value.text()))?;
            (!name.is_empty()).then_some(name)
        }
        None => {
            let name = clean_name(statement.key_token()?.text());
            (!name.is_empty()).then_some(name)
        }
    }
}

fn extract_declared_namespaces(
    database: &mut ContentDb,
    type_name: &Name,
    top_level: &[SyntaxNode],
    file: FileId,
) {
    for node in top_level {
        let Some(statement) = Statement::cast(node.clone()) else {
            continue;
        };
        let Some(key) = statement.key_token() else {
            continue;
        };
        if !key.text().eq_ignore_ascii_case("add_namespace") {
            continue;
        }
        let Some(value) = statement.value() else {
            continue;
        };
        let namespace = clean_name(&value.text());
        if namespace.is_empty() {
            continue;
        }
        database.record(
            type_name,
            namespace,
            SymbolLoc {
                site: FileSpan::new(file, text_span(value.syntax())),
            },
            false,
        );
    }
}

/// Advisor characters declare their idea token inside `advisor = { idea_token = ... }`;
/// the token is an idea id in script and must resolve as an idea reference.
fn extract_advisor_idea_tokens(
    database: &mut ContentDb,
    type_name: &Name,
    top_level: &[SyntaxNode],
    file: FileId,
) {
    let mut tokens: Vec<(Name, Span)> = Vec::new();
    for node in top_level {
        collect_advisor_idea_tokens(node, &mut tokens);
    }
    for (token, span) in tokens {
        database.record(
            type_name,
            token,
            SymbolLoc {
                site: FileSpan::new(file, span),
            },
            false,
        );
    }
}

fn collect_advisor_idea_tokens(node: &SyntaxNode, tokens: &mut Vec<(Name, Span)>) {
    let Some(statement) = Statement::cast(node.clone()) else {
        return;
    };
    if statement.key_is("advisor")
        && let Some(block) = statement.block()
    {
        for child in block.statements() {
            if !child.key_is("idea_token") {
                continue;
            }
            let Some(value) = child.value() else {
                continue;
            };
            let token = clean_name(&value.text());
            if token.is_empty() {
                continue;
            }
            tokens.push((token, text_span(value.syntax())));
        }
    }
    if let Some(block) = statement.block() {
        for child in block.elements() {
            collect_advisor_idea_tokens(&child, tokens);
        }
    }
}

/// Indexes English localisation keys.
pub struct LocalisationExtractor {
    type_name: Name,
}

impl LocalisationExtractor {
    /// Creates the extractor.
    #[must_use]
    pub fn new() -> Self {
        Self {
            type_name: Name::new(LOCALISATION_TYPE),
        }
    }
}

impl Default for LocalisationExtractor {
    fn default() -> Self {
        Self::new()
    }
}

impl Extractor for LocalisationExtractor {
    fn matches(&self, relative: &str) -> bool {
        relative.starts_with("localisation/")
            && (relative.ends_with(".yml") || relative.ends_with(".txt"))
    }

    fn is_script_source(&self) -> bool {
        false
    }

    fn extract(&self, context: &mut ExtractContext<'_>) -> Result<(), IndexError> {
        let text = context.parse.text();
        let path_language = localisation_language_from_path(context.relative.as_str());
        let mut language = path_language.clone();
        let mut offset = 0_usize;
        for line in text.split_inclusive('\n') {
            let trimmed = localisation_line(line);
            if trimmed.is_empty() || trimmed.starts_with('#') {
                offset = offset.saturating_add(line.len());
                continue;
            }
            if let Some(header) = trimmed
                .strip_prefix("l_")
                .and_then(|rest| rest.strip_suffix(':'))
            {
                let header = Name::new(header.trim());
                if !header.is_empty() {
                    language = Some(header);
                }
                offset = offset.saturating_add(line.len());
                continue;
            }
            let Some(language) = &language else {
                offset = offset.saturating_add(line.len());
                continue;
            };
            if let Some((key, line_offset)) = localisation_key(trimmed, line) {
                let key_start = offset.saturating_add(line_offset);
                let location = SymbolLoc {
                    site: FileSpan::new(
                        context.file,
                        Span::new(key_start, key_start.saturating_add(key.as_str().len())),
                    ),
                };
                if is_english_name(language) {
                    context
                        .database
                        .record(&self.type_name, key.clone(), location.clone(), false);
                }
                context
                    .database
                    .localisation_languages
                    .entry(language.clone())
                    .or_default()
                    .insert(key.clone());
                context
                    .database
                    .localisation_locations
                    .entry(key)
                    .or_default()
                    .push(location.clone());
                context
                    .database
                    .localisation_files
                    .entry(language.clone())
                    .or_insert(location);
            }
            offset = offset.saturating_add(line.len());
        }
        Ok(())
    }
}

/// Line text used for localisation classification, without a UTF-8 BOM.
///
/// Localisation files usually start with a BOM, which the lexer keeps as trivia and `str::trim`
/// does not remove because U+FEFF is not Unicode whitespace. Classifying the BOM-free view keeps
/// the first line readable as a comment or `l_<language>:` header; byte offsets still come from
/// the raw line in [`Extractor::extract`].
fn localisation_line(line: &str) -> &str {
    line.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}')
}

/// Language derived from the `localisation/<language>/...` directory layout.
///
/// Files directly under `localisation/` (for example `localisation/languages.yml`) are not in a
/// language directory, so their file name must not be mistaken for a language. Their language
/// comes from the `l_<language>:` header line instead, or stays unknown.
fn localisation_language_from_path(relative: &str) -> Option<Name> {
    let mut parts = relative.split('/');
    parts.next()?;
    let language = parts.next()?;
    // The file itself has to be the third component; otherwise the "language" segment is a
    // top-level file name such as `languages.yml`.
    parts.next()?;
    (!language.is_empty()).then(|| Name::new(language))
}

fn is_english_name(language: &Name) -> bool {
    language.as_str().eq_ignore_ascii_case("english")
}

/// Extracts `(key, byte offset in line)` from a `key:version "text"`/`key=text` line.
fn localisation_key(trimmed: &str, line: &str) -> Option<(Name, usize)> {
    let separator = trimmed.find(':').or_else(|| trimmed.find('='))?;
    let key = trimmed[..separator].trim();
    if key.is_empty()
        || key.chars().any(char::is_whitespace)
        || key.starts_with('"')
        || key.starts_with("l_")
    {
        return None;
    }
    let offset = line.find(key).unwrap_or(0);
    Some((Name::new(key), offset))
}

/// Indexes `spriteType` names from `.gfx` files.
pub struct GfxExtractor {
    type_name: Name,
}

impl GfxExtractor {
    /// Creates the extractor.
    #[must_use]
    pub fn new() -> Self {
        Self {
            type_name: Name::new(GFX_TYPE),
        }
    }
}

impl Default for GfxExtractor {
    fn default() -> Self {
        Self::new()
    }
}

impl Extractor for GfxExtractor {
    fn matches(&self, relative: &str) -> bool {
        relative.starts_with("interface/") && relative.ends_with(".gfx")
    }

    fn is_script_source(&self) -> bool {
        false
    }

    fn extract(&self, context: &mut ExtractContext<'_>) -> Result<(), IndexError> {
        let parse = context.parse;
        let Some(source) = SourceFile::cast(parse.syntax()) else {
            return Ok(());
        };
        let mut sprites: Vec<(Name, Span)> = Vec::new();
        for element in source.elements() {
            collect_sprite_types(&element, &mut sprites);
        }
        for (name, span) in sprites {
            context.database.record(
                &self.type_name,
                name,
                SymbolLoc {
                    site: FileSpan::new(context.file, span),
                },
                false,
            );
        }
        Ok(())
    }
}

fn collect_sprite_types(node: &SyntaxNode, sprites: &mut Vec<(Name, Span)>) {
    let Some(statement) = Statement::cast(node.clone()) else {
        return;
    };
    if statement
        .key_token()
        .is_some_and(|key| key.text().eq_ignore_ascii_case("spriteType"))
        && let Some(block) = statement.block()
    {
        for child in block.statements() {
            if !child
                .key_token()
                .is_some_and(|key| key.text().eq_ignore_ascii_case("name"))
            {
                continue;
            }
            let Some(value) = child.value() else {
                continue;
            };
            let name = clean_name(&value.text());
            if name.is_empty() {
                continue;
            }
            sprites.push((name, text_span(value.syntax())));
        }
    }
    if let Some(block) = statement.block() {
        for child in block.elements() {
            collect_sprite_types(&child, sprites);
        }
    }
}

/// Strips quotes and surrounding whitespace from an atom read out of the syntax tree.
pub(crate) fn clean_name(raw: &str) -> Name {
    Name::new(unquote(raw).trim())
}

fn text_span(node: &SyntaxNode) -> Span {
    let range = node.text_range();
    Span::new(
        u32::from(range.start()) as usize,
        u32::from(range.end()) as usize,
    )
}
