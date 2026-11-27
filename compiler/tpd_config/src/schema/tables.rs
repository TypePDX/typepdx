//! Schema tables and their shared value types.

use std::collections::{BTreeMap, BTreeSet};

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use tpd_span::{Name, Span};

use crate::cwt::ScopeOverrides;

use super::index::{SchemaCache, SchemaIndex};

/// Which CWTools revision produced the tables.
#[derive(Debug, Clone, Eq, PartialEq, Serialize, Deserialize)]
pub struct Provenance {
    /// CWTools config repository URL.
    pub repo: String,
    /// Pinned commit hash.
    pub commit: String,
    /// Date the commit was pinned (`YYYY-MM-DD`).
    pub pinned_at: String,
}

/// Root-relative location of a table entry inside the CWTools config tree.
#[derive(Debug, Clone, Eq, PartialEq, Serialize, Deserialize)]
pub struct SourceLoc {
    /// Root-relative file path with forward slashes.
    pub file: Name,
    /// Byte range inside that file.
    pub span: Span,
}

/// Occurrence cardinality (`## cardinality = min..max`).
#[derive(Debug, Clone, Copy, Eq, PartialEq, Serialize, Deserialize)]
pub struct Cardinality {
    /// Minimum required occurrences.
    pub min: u32,
    /// Maximum occurrences; `None` means unbounded.
    pub max: Option<u32>,
}

impl Cardinality {
    /// `0..inf`.
    pub const ANY: Self = Self { min: 0, max: None };
    /// `0..1`.
    pub const OPTIONAL: Self = Self {
        min: 0,
        max: Some(1),
    };
    /// `1..1`.
    pub const REQUIRED: Self = Self {
        min: 1,
        max: Some(1),
    };
}

impl Default for Cardinality {
    fn default() -> Self {
        Self::ANY
    }
}

/// Severity annotation of a rule.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    /// Hard error.
    Error,
    /// Warning.
    Warning,
    /// Informational notice.
    Information,
    /// Hint.
    Hint,
}

impl Severity {
    /// Parses a CWTools severity token; the CWTools default is `error`.
    #[must_use]
    pub fn from_token(token: Option<&str>) -> Self {
        match token {
            Some("warning") => Self::Warning,
            Some("information" | "info") => Self::Information,
            Some("hint") => Self::Hint,
            _ => Self::Error,
        }
    }
}

/// Scope the contents of one rule block enter.
///
/// CWTools annotates fields with `## push_scope = state` (the block's contents run in that
/// scope) and `## replace_scope = { this = ... root = ... from = ... }` (the block's scope
/// keywords resolve against the given scopes). Lowering uses both when it lowers a call's
/// argument block or a content definition body.
#[derive(Debug, Clone, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct FieldScope {
    /// Scope pushed by the field's block (`## push_scope`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub push: Option<Name>,
    /// Scope bindings replaced for the block's contents (`## replace_scope`).
    #[serde(default, skip_serializing_if = "ScopeOverrides::is_empty")]
    pub replace: ScopeOverrides,
}

impl FieldScope {
    /// True when the field declares no scope behaviour.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.push.is_none() && self.replace.is_empty()
    }
}

/// One named field inside a block rule.
#[derive(Debug, Clone, Eq, PartialEq, Serialize, Deserialize)]
pub struct RuleField {
    /// Raw key (may be `<spriteType>`, `alias_name[trigger]`, ...).
    pub key: Name,
    /// Accepted value shape.
    pub rhs: RuleShape,
    /// Allowed occurrence count of the field inside its block.
    pub cardinality: Cardinality,
    /// Severity attached to violations of this field.
    pub severity: Severity,
    /// Scope the field's own block enters, when the config declares one.
    #[serde(default, skip_serializing_if = "FieldScope::is_empty")]
    pub scope: FieldScope,
}

/// One subtype of a content type (`subtype[country_event] = { ... }`).
#[derive(Debug, Clone, Eq, PartialEq, Serialize, Deserialize)]
pub struct TypeSubtype {
    /// Subtype name (`country_event`, `hidden`, ...).
    pub name: Name,
    /// Top-level keys defining this subtype (`## type_key_filter`).
    pub type_key_filter: Vec<Name>,
    /// Sibling subtypes that exclude this one when they match (`## only_if_not`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub only_if_not: Vec<Name>,
    /// Scope pushed by the definition (`## push_scope`).
    pub push_scope: Option<Name>,
    /// Additional definition fields contributed by the subtype.
    pub rule: RuleShape,
}

/// Complex enum definition (`complex_enum[country_tags] = { path = ... }`).
///
/// The optional `name` rule describes where the accepted values appear inside the files
/// under `path`: atoms are captured at the `enum_name` placeholder, and wildcard keys
/// (`scalar`, `int`, `<type>`, `alias[...]`) match the corresponding script keys (see
/// [`is_wildcard_key`]).
#[derive(Debug, Clone, Eq, PartialEq, Serialize, Deserialize)]
pub struct ComplexEnumDef {
    /// Project path whose files contain the enum values.
    pub path: Name,
    /// Whether the path is relative to the game root.
    pub start_from_root: bool,
    /// Only this file name provides values (`path_file = ...`).
    #[serde(default)]
    pub path_file: Option<Name>,
    /// Only files with this extension provide values (`path_extension = ...`).
    #[serde(default)]
    pub path_extension: Option<Name>,
    /// Rule locating the value inside a definition block; `None` when the config does not
    /// describe one.
    #[serde(default)]
    pub name_rule: Option<RuleShape>,
    /// Source location.
    pub loc: SourceLoc,
}

/// A block rule: named fields plus positional/unkeyed items.
#[derive(Debug, Clone, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct RuleBlock {
    /// Named fields.
    pub fields: Vec<RuleField>,
    /// Bare atoms or anonymous blocks.
    pub items: Vec<RuleShape>,
}

/// True when a CWTools field key is a key pattern instead of a literal field name.
///
/// CWTools spells wildcard keys as `scalar` (any key), `int` (integer key), typed
/// references (`<idea>`), aliases/enums/value sets (`alias_name[...]`, `enum[...]`,
/// `value[...]`) and bracketed variants; those keys match script keys generically rather
/// than opening a literal field.
#[must_use]
pub fn is_wildcard_key(key: &str) -> bool {
    // `subtype[...]` declarations nested inside a block are alternative-body fragments, not
    // key patterns: treating them as wildcards would make them accept every script key.
    if key.starts_with("subtype[") {
        return false;
    }
    matches!(key, "scalar" | "int" | "...")
        || key.starts_with('<')
        || key.contains('[')
        || key.contains(' ')
}

/// Whether the key pattern accepts an actual script key.
#[must_use]
pub fn wildcard_key_matches(pattern: &str, key: &str) -> bool {
    match pattern {
        "int" => key.parse::<i64>().is_ok(),
        _ => true,
    }
}

/// Accepted value shape of a rule.
#[derive(Debug, Clone, Eq, PartialEq, Serialize, Deserialize)]
pub enum RuleShape {
    /// A single atom rule (`variable_field`, `<idea>`, `enum[country_tags]`, ...).
    Atom(Name),
    /// Alternatives (`a | b`).
    Union(Vec<RuleShape>),
    /// A block rule.
    Block(RuleBlock),
}

/// One accepted form of an effect (`alias[effect:NAME]`).
#[derive(Debug, Clone, Eq, PartialEq, Serialize, Deserialize)]
pub struct EffectOverload {
    /// Scopes in which the effect is valid.
    pub scopes: Vec<Name>,
    /// Scope produced by iterator/scoped-block effects (`## push_scope`).
    pub scope_out: Option<Name>,
    /// Argument shape.
    pub rhs: RuleShape,
    /// Cardinality of the effect itself.
    pub cardinality: Cardinality,
    /// Severity of violations.
    pub severity: Severity,
    /// DLC required by split CWTools files.
    pub requires_dlc: Option<Name>,
    /// `###` documentation.
    pub docs: String,
    /// Source location.
    pub loc: SourceLoc,
}

/// One accepted form of a trigger (`alias[trigger:NAME]`).
#[derive(Debug, Clone, Eq, PartialEq, Serialize, Deserialize)]
pub struct TriggerOverload {
    /// Scopes in which the trigger is valid.
    pub scopes: Vec<Name>,
    /// Scope produced by iterator/scoped-block triggers (`## push_scope`).
    #[serde(default)]
    pub scope_out: Option<Name>,
    /// Argument shape.
    pub rhs: RuleShape,
    /// Cardinality of the trigger itself.
    pub cardinality: Cardinality,
    /// Severity of violations.
    pub severity: Severity,
    /// DLC required by split CWTools files.
    pub requires_dlc: Option<Name>,
    /// `###` documentation.
    pub docs: String,
    /// Source location.
    pub loc: SourceLoc,
}

/// Modifier definition: name, category and supported scopes.
#[derive(Debug, Clone, Eq, PartialEq, Serialize, Deserialize)]
pub struct ModifierDef {
    /// CWTools modifier category (`country`, `state`, `army`, ...).
    pub category: Name,
    /// Scopes supported by the category.
    pub scopes: Vec<Name>,
    /// Source location.
    pub loc: SourceLoc,
}

/// Scope kind definition (`scopes = { Country = { aliases = { country } } }`).
#[derive(Debug, Clone, Eq, PartialEq, Serialize, Deserialize)]
pub struct ScopeDef {
    /// Display name (`Country`, `Unit Leader`, ...).
    pub name: Name,
    /// Script aliases (`country`, `unit_leader`, ...).
    pub aliases: Vec<Name>,
    /// Parent scopes (`is_subscope_of`).
    pub is_subscope_of: Vec<Name>,
    /// Source location.
    pub loc: SourceLoc,
}

/// Definition schema for a content type (`type[focus]`, ...).
#[derive(Debug, Clone, Eq, PartialEq, Serialize, Deserialize)]
pub struct TypeDef {
    /// Type name.
    pub name: Name,
    /// Directory containing definitions (root-relative).
    pub path: Name,
    /// Field holding the definition name; `None` means "use the block key".
    pub name_field: Option<Name>,
    /// Keys to descend through before definitions.
    pub skip_root_keys: Vec<Name>,
    /// Required top-level key filter.
    pub type_key_filter: Vec<Name>,
    /// Name prefix filter.
    pub starts_with: Option<Name>,
    /// Only this file name counts.
    pub path_file: Option<Name>,
    /// Only files with this extension count.
    pub path_extension: Option<Name>,
    /// Only files directly inside `path` count.
    pub path_strict: bool,
    /// One definition per file (`type_per_file = yes`); named by the file stem.
    #[serde(default)]
    pub type_per_file: bool,
    /// Definitions must be unique.
    pub unique: bool,
    /// Definition body rule (structural keys excluded), merged across subtype fragments.
    pub rule: RuleShape,
    /// Subtypes declared inside the type or in matching rule fragments.
    pub subtypes: Vec<TypeSubtype>,
    /// Source location.
    pub loc: SourceLoc,
}

/// Loc/scope link definition (`links = { capital = { output_scope = state } }`).
#[derive(Debug, Clone, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct LinkDef {
    /// Documentation string.
    pub desc: Option<Name>,
    /// Input scopes.
    pub input_scopes: Vec<Name>,
    /// Output scope.
    pub output_scope: Option<Name>,
    /// Prefix for chained links.
    pub prefix: Option<Name>,
    /// Data source type reference.
    pub data_source: Option<Name>,
    /// Source location.
    pub loc: Option<SourceLoc>,
}

/// Counts of generated tables; the stable part of the schema summary.
#[derive(Debug, Clone, Copy, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct SchemaStats {
    /// Number of `.cwt` files consumed.
    pub cwt_files: usize,
    /// Number of top-level entries consumed.
    pub cwt_entries: usize,
    /// Effect names.
    pub effects: usize,
    /// Effect overloads.
    pub effect_overloads: usize,
    /// Trigger names.
    pub triggers: usize,
    /// Trigger overloads.
    pub trigger_overloads: usize,
    /// Modifier names.
    pub modifiers: usize,
    /// Modifier categories.
    pub modifier_categories: usize,
    /// Scope kinds.
    pub scopes: usize,
    /// Definition types.
    pub types: usize,
    /// Enums.
    pub enums: usize,
    /// Value sets.
    pub values: usize,
    /// Fields carrying an explicit cardinality annotation.
    pub cardinalities: usize,
    /// Content-type subtypes.
    pub subtypes: usize,
    /// Complex enums.
    pub complex_enums: usize,
    /// Links.
    pub links: usize,
}

/// Complete generated schema.
#[derive(Debug, Clone, Eq, PartialEq, Serialize, Deserialize)]
pub struct Schema {
    /// Pinned CWTools revision.
    pub provenance: Provenance,
    /// Table counts.
    pub stats: SchemaStats,
    /// Effect name to accepted overloads.
    pub effects: IndexMap<Name, Vec<EffectOverload>>,
    /// Trigger name to accepted overloads.
    pub triggers: IndexMap<Name, Vec<TriggerOverload>>,
    /// Modifier name to definition.
    pub modifiers: IndexMap<Name, ModifierDef>,
    /// Modifier category to supported scopes.
    pub modifier_categories: IndexMap<Name, Vec<Name>>,
    /// Scope display name to definition.
    pub scopes: IndexMap<Name, ScopeDef>,
    /// Type name to definition schema.
    pub types: IndexMap<Name, TypeDef>,
    /// Enum name to values.
    pub enums: IndexMap<Name, Vec<Name>>,
    /// Value set name to accepted atoms.
    pub values: IndexMap<Name, Vec<Name>>,
    /// Complex enums whose values are extracted from the project.
    ///
    /// A name may be declared in several config files and CWTools unions the values of every
    /// declaration, so each name keeps its list of definitions.
    pub complex_enums: IndexMap<Name, Vec<ComplexEnumDef>>,
    /// Enum name to literal atoms declared beside it in the same key alternatives.
    ///
    /// CWTools configs spell a literal alternative next to a typed rule for one key
    /// (`phase = enum[phases]` and `phase = no`); such atoms are keywords, not enum values, so
    /// reference collection consults this table before recording an enum reference.
    #[serde(default)]
    pub enum_literals: BTreeMap<Name, BTreeSet<Name>>,
    /// Loc/scope links.
    pub links: IndexMap<Name, LinkDef>,
    /// Wildcard effect aliases (`<scripted_effect>`): user-defined names are valid.
    pub effect_wildcards: Vec<Name>,
    /// Wildcard trigger aliases (`<scripted_trigger>`).
    pub trigger_wildcards: Vec<Name>,
    /// Derived lookups built on first use; skipped by serde, equality and clones.
    #[serde(skip)]
    cache: SchemaCache,
}

impl Schema {
    /// Creates an empty schema with the given provenance.
    ///
    /// Used by tests and by embedders that assemble tables manually.
    #[must_use]
    pub fn new(provenance: Provenance) -> Self {
        Self {
            provenance,
            stats: SchemaStats::default(),
            effects: IndexMap::new(),
            triggers: IndexMap::new(),
            modifiers: IndexMap::new(),
            modifier_categories: IndexMap::new(),
            scopes: IndexMap::new(),
            types: IndexMap::new(),
            enums: IndexMap::new(),
            values: IndexMap::new(),
            complex_enums: IndexMap::new(),
            enum_literals: BTreeMap::new(),
            links: IndexMap::new(),
            effect_wildcards: Vec::new(),
            trigger_wildcards: Vec::new(),
            cache: SchemaCache::default(),
        }
    }

    /// Derived, typed lookups over the tables, built on first use.
    ///
    /// The index is cache-only: it is skipped by serde, ignored by equality and does not
    /// affect [`Schema::summary`] or the serialised JSON.
    #[must_use]
    pub fn index(&self) -> &SchemaIndex {
        self.cache.get(self)
    }
}

/// CI-friendly summary of a generated schema.
#[derive(Debug, Clone, Eq, PartialEq, Serialize, Deserialize)]
pub struct SchemaSummary {
    /// Pinned CWTools revision.
    pub provenance: Provenance,
    /// Table counts.
    pub stats: SchemaStats,
    /// BLAKE3-256 hex digest of the serialised schema.
    pub digest: String,
}
