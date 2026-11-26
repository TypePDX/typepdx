//! Complex enum value extraction.
//!
//! CWTools `complex_enum[...]` entries do not list their values. They name a project path
//! plus a `name` rule that locates the accepted values inside the files below that path;
//! this extractor applies the rule to the parsed tree and records the values, so checks
//! validate references against what the project declares instead of guessing a content type
//! from the same directory.
//!
//! The rule is matched the way CWTools reads it: a `name` rule describes the *contents* of a
//! clause, `enum_name` is the value placeholder (a bare atom, or the statement key when it
//! appears as a field key), wildcard keys (`scalar`, `int`, `<type>`, `alias[...]`, ...)
//! match script keys generically, and a rule without `start_from_root` is applied to every
//! top-level clause rather than to the file root.

use tpd_config::{
    ComplexEnumDef, RuleBlock, RuleShape, Schema, is_wildcard_key, wildcard_key_matches,
};
use tpd_span::Name;
use tpd_syntax::{AstNode, Block, SourceFile, Statement, SyntaxNode, Value};

use crate::IndexError;
use crate::extract::{ExtractContext, Extractor};
use crate::extractors::clean_name;

/// Placeholder key/value that marks where one complex enum value appears.
const ENUM_NAME: &str = "enum_name";

/// Extracts complex enum values from the project files the schema definitions point at.
pub struct ComplexEnumExtractor<'a> {
    rules: Vec<EnumRule<'a>>,
}

impl<'a> ComplexEnumExtractor<'a> {
    /// Builds the extractor from the schema's complex enum definitions.
    ///
    /// A name may be declared by several config files; CWTools unions the values of every
    /// declaration, so every definition contributes its own path and rule. Definitions
    /// without a `path` or `name` rule do not describe where their values live and are
    /// skipped; those enums stay unvalidated, as before.
    #[must_use]
    pub fn new(schema: &'a Schema) -> Self {
        let rules = schema
            .complex_enums
            .iter()
            .flat_map(|(name, definitions)| {
                definitions
                    .iter()
                    .filter_map(move |definition| EnumRule::new(name, definition))
            })
            .collect();
        Self { rules }
    }
}

impl Extractor for ComplexEnumExtractor<'_> {
    fn matches(&self, relative: &str) -> bool {
        self.rules.iter().any(|rule| rule.matches(relative))
    }

    fn is_script_source(&self) -> bool {
        false
    }

    fn extract(&self, context: &mut ExtractContext<'_>) -> Result<(), IndexError> {
        let Some(source) = SourceFile::cast(context.parse.syntax()) else {
            return Ok(());
        };
        for rule in &self.rules {
            if !rule.matches(context.relative.as_str()) {
                continue;
            }
            let mut values = Vec::new();
            rule.capture(&source, &mut values);
            if values.is_empty() {
                continue;
            }
            context
                .database
                .complex_enum_values
                .entry(rule.name.clone())
                .or_default()
                .extend(values);
        }
        Ok(())
    }
}

/// One complex enum definition, precomputed for path matching.
struct EnumRule<'a> {
    name: &'a Name,
    prefix: String,
    file: Option<&'a Name>,
    extension: String,
    start_from_root: bool,
    name_rule: &'a RuleShape,
}

impl<'a> EnumRule<'a> {
    fn new(name: &'a Name, definition: &'a ComplexEnumDef) -> Option<Self> {
        let name_rule = definition.name_rule.as_ref()?;
        let directory = enum_directory(definition.path.as_str())?;
        let extension = definition.path_extension.as_ref().map_or_else(
            || ".txt".to_owned(),
            |extension| {
                let extension = extension.as_str().trim();
                if extension.starts_with('.') {
                    extension.to_owned()
                } else {
                    format!(".{extension}")
                }
            },
        );
        Some(Self {
            name,
            prefix: format!("{directory}/"),
            file: definition.path_file.as_ref(),
            extension,
            start_from_root: definition.start_from_root,
            name_rule,
        })
    }

    fn matches(&self, relative: &str) -> bool {
        if let Some(file) = self.file {
            let Some((parent, name)) = relative.rsplit_once('/') else {
                return false;
            };
            return name == file.as_str() && parent == self.directory();
        }
        relative.starts_with(&self.prefix) && relative.ends_with(&self.extension)
    }

    fn directory(&self) -> &str {
        self.prefix.strip_suffix('/').unwrap_or(&self.prefix)
    }

    fn capture(&self, source: &SourceFile, values: &mut Vec<Name>) {
        if self.start_from_root {
            match_rule(source.syntax(), self.name_rule, values);
            return;
        }
        // CWTools applies a non-root rule to the contents of every top-level clause, so a
        // path such as `game/map` can select `continent.txt` without the rule naming the
        // enclosing `continents` key.
        for element in source.elements() {
            if let Some(block) = element_block(&element) {
                match_rule(block.syntax(), self.name_rule, values);
            }
        }
    }
}

/// Directory a complex enum scans, relative to the project roots.
fn enum_directory(path: &str) -> Option<String> {
    let path = path.trim();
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

/// The block whose contents a top-level element carries.
fn element_block(element: &SyntaxNode) -> Option<Block> {
    if let Some(statement) = Statement::cast(element.clone()) {
        return statement.block();
    }
    Block::cast(element.clone())
}

fn match_rule(node: &SyntaxNode, rule: &RuleShape, values: &mut Vec<Name>) {
    match rule {
        RuleShape::Atom(atom) => capture_bare_values(node, atom, values),
        RuleShape::Block(block) => match_block(node, block, values),
        RuleShape::Union(variants) => {
            for variant in variants {
                match_rule(node, variant, values);
            }
        }
    }
}

/// Matches a block rule against the contents of the clause `node`.
fn match_block(node: &SyntaxNode, block: &RuleBlock, values: &mut Vec<Name>) {
    // Bare items describe unkeyed values; nested block items match anonymous blocks.
    for item in &block.items {
        match item {
            RuleShape::Atom(atom) => capture_bare_values(node, atom, values),
            RuleShape::Block(nested) => {
                for child in child_blocks(node) {
                    match_block(child.syntax(), nested, values);
                }
            }
            RuleShape::Union(variants) => {
                for variant in variants {
                    match_rule(node, variant, values);
                }
            }
        }
    }
    for field in &block.fields {
        let key = field.key.as_str();
        if key.eq_ignore_ascii_case(ENUM_NAME) {
            capture_statement_keys(node, &field.rhs, values);
        } else if is_wildcard_key(key) {
            for statement in statements(node) {
                if statement
                    .key_token()
                    .is_some_and(|token| wildcard_key_matches(key, token.text()))
                {
                    capture_field(&statement, &field.rhs, values);
                }
            }
        } else {
            for statement in statements(node).filter(|statement| statement.key_is(key)) {
                capture_field(&statement, &field.rhs, values);
            }
        }
    }
}

fn statements(node: &SyntaxNode) -> impl Iterator<Item = Statement> + '_ {
    node.children().filter_map(Statement::cast)
}

fn child_blocks(node: &SyntaxNode) -> impl Iterator<Item = Block> + '_ {
    node.children().filter_map(Block::cast)
}

/// Captures the unkeyed atom values directly inside the matched clause.
fn capture_bare_values(node: &SyntaxNode, atom: &Name, values: &mut Vec<Name>) {
    if !atom.as_str().eq_ignore_ascii_case(ENUM_NAME) {
        return;
    }
    for element in node.children() {
        if let Some(value) = Value::cast(element) {
            record_value(&value, values);
        }
    }
}

/// Captures statement keys at an `enum_name = ...` placeholder.
fn capture_statement_keys(node: &SyntaxNode, rule: &RuleShape, values: &mut Vec<Name>) {
    for statement in statements(node) {
        if !value_shape_matches(&statement, rule) {
            continue;
        }
        if let Some(key) = statement.key_token() {
            let name = clean_name(key.text());
            // Script constants (`@name = value`) are values, not content names.
            if !name.is_empty() && !name.as_str().starts_with('@') {
                values.push(name);
            }
        }
        // A block rule under the placeholder locates further values inside the keyed block.
        if let RuleShape::Block(nested) = rule
            && let Some(block) = statement.block()
        {
            match_block(block.syntax(), nested, values);
        }
    }
}

/// Captures the value of a plain field whose rule places the `enum_name` placeholder there.
fn capture_field(statement: &Statement, rule: &RuleShape, values: &mut Vec<Name>) {
    match rule {
        RuleShape::Atom(atom) if atom.as_str().eq_ignore_ascii_case(ENUM_NAME) => {
            if let Some(value) = statement.value() {
                record_value(&value, values);
            }
        }
        RuleShape::Block(nested) => {
            if let Some(block) = statement.block() {
                match_block(block.syntax(), nested, values);
            }
        }
        RuleShape::Union(variants) => {
            for variant in variants {
                capture_field(statement, variant, values);
            }
        }
        RuleShape::Atom(_) => {}
    }
}

/// Whether a statement value has the shape an `enum_name = ...` placeholder describes.
fn value_shape_matches(statement: &Statement, rule: &RuleShape) -> bool {
    match rule {
        RuleShape::Block(_) => statement.block().is_some(),
        RuleShape::Union(variants) => variants
            .iter()
            .any(|variant| value_shape_matches(statement, variant)),
        RuleShape::Atom(atom) => {
            let Some(value) = statement.value() else {
                return false;
            };
            let text = value.text();
            match atom.as_str() {
                "int" => text.parse::<i64>().is_ok(),
                // `scalar` and typed wildcards accept any atom value; a literal only
                // accepts its own text (CWTools compares the leaf value).
                literal if is_wildcard_key(literal) => true,
                literal => text == literal,
            }
        }
    }
}

fn record_value(value: &Value, values: &mut Vec<Name>) {
    let name = clean_name(&value.text());
    if !name.is_empty() {
        values.push(name);
    }
}
