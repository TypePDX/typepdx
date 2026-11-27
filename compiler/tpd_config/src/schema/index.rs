//! Derived, typed schema lookups.
//!
//! The generated [`Schema`] mirrors CWTools data almost literally: effect scopes are raw
//! strings, argument rules are rule names and structural entries are keyed by whatever the
//! pinned config declared. Consumers would otherwise repeat the same expansion and
//! classification work, so [`SchemaIndex`] derives those facts once.
//! [`Schema::index`](super::Schema::index) caches an instance: the cache is never
//! serialised, never part of the digest, ignored by equality and clones start empty.

use std::cell::OnceCell;

mod scopes;
use scopes::{collect_scope_names, scope_aliases, scope_set, scope_super_scopes};
use std::collections::HashMap;
use std::fmt;

use tpd_span::Name;

use super::{RuleShape, Schema};

/// Number of scope names addressable by a [`ScopeSet`] (`u128` has 128 bits).
const MAX_SCOPE_IDS: usize = u128::BITS as usize;

/// Compact identifier for one scope name inside a [`SchemaIndex`].
///
/// Ids are assigned in sorted name order, so they are stable for a given schema and do not
/// depend on table iteration order. A [`ScopeSet`] uses an id as a bit position.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub struct ScopeId(u8);

impl ScopeId {
    /// Zero-based bit position inside a [`ScopeSet`].
    #[must_use]
    pub const fn index(self) -> usize {
        self.0 as usize
    }
}

/// Set of scopes stored as a bit mask.
///
/// The universal set (see [`ScopeSet::any`]) carries the resolver's "no scope restriction"
/// meaning: a missing scope annotation and an explicit `any` both map to it.
#[derive(Debug, Clone, Copy, Default, Eq, PartialEq, Hash)]
pub struct ScopeSet(u128);

impl ScopeSet {
    /// No scope matches.
    #[must_use]
    pub const fn empty() -> Self {
        Self(0)
    }

    /// Every scope matches.
    #[must_use]
    pub const fn any() -> Self {
        Self(u128::MAX)
    }

    /// Adds one scope id.
    pub fn insert(&mut self, id: ScopeId) {
        self.0 |= 1u128 << id.index();
    }

    /// True when the set contains `id`.
    #[must_use]
    pub const fn contains(self, id: ScopeId) -> bool {
        self.0 & (1u128 << id.index()) != 0
    }

    /// True when no scope matches.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Union of two sets.
    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

/// Value constraint described by a [`RuleShape::Atom`] rule.
///
/// [`AtomRule::parse`] mirrors the resolver's `atom_type_problem` value checks and
/// `ref_from_rule` reference classification. The scalar variants enforce their value type in
/// [`AtomRule::accepts`]; reference variants only classify the target, because resolving it
/// needs the content index, which a schema cannot see.
#[derive(Debug, Clone, PartialEq)]
pub enum AtomRule {
    /// Integer atom (`int`, `integer`).
    Int,
    /// Floating-point atom (`float`, `number`, `percentage`, ...).
    Float {
        /// Inclusive lower bound when the rule declares `min..max`.
        min: Option<f64>,
        /// Inclusive upper bound when the rule declares `min..max`.
        max: Option<f64>,
    },
    /// Boolean atom (`bool`): `yes` or `no`.
    Bool,
    /// Date atom (`date`, `date_field`): digits with `.`/`-` separators.
    Date,
    /// `value_set[name]` / `value[name]`: an atom from `Schema.values[name]`.
    ValueSet(Name),
    /// `enum[name]`: an atom from a static or complex enum.
    Enum(Name),
    /// `<type>`: a reference to a content type.
    ContentType(Name),
    /// `scope[name]`: a scope reference such as a state id or country tag.
    Scope(Name),
    /// `localisation_inline` / `<localisation>`: a localisation key.
    LocalisationKey,
    /// `<spriteType>` / `<gfx>`: a `GFX_` sprite name.
    Sprite,
    /// `variable_field` family: a `var:` or `temp_var:` reference.
    VariableField,
    /// Any other rule; the original rule name is kept for diagnostics.
    Opaque(Name),
}

impl AtomRule {
    /// Classifies one CWTools atom rule name.
    #[must_use]
    pub fn parse(rule: &Name) -> Self {
        let raw = rule.as_str().trim();
        let (base, args) = split_rule(raw);
        match base {
            "int" | "integer" => Self::Int,
            "float" | "number" => Self::float_rule(args),
            "percentage_field" | "percentage" => Self::Float {
                min: None,
                max: None,
            },
            "bool" => Self::Bool,
            "date_field" | "date" => Self::Date,
            "value_set" | "value" => Self::named_rule(args, rule, Self::ValueSet),
            "enum" => Self::named_rule(args, rule, Self::Enum),
            "scope" => Self::named_rule(args, rule, Self::Scope),
            "localisation_inline" => Self::LocalisationKey,
            "variable_field" | "int_variable_field" | "value_field" | "int_value_field" => {
                Self::VariableField
            }
            other => Self::content_type_rule(other).unwrap_or_else(|| Self::Opaque(rule.clone())),
        }
    }

    /// True when the rule accepts `value` as a valid atom.
    ///
    /// Scalar checks mirror the resolver's `atom_type_problem`: integers, floats (including
    /// the optional range), percentages, booleans and dates. Value-set membership needs the
    /// schema's value table, so the rule only rejects empty atoms there; the reference rules
    /// (`Enum`, `ContentType`, `Scope`, `LocalisationKey`, `Sprite`, `VariableField`)
    /// likewise accept any non-empty atom because their target is validated against the
    /// content index rather than against the rule text.
    #[must_use]
    pub fn accepts(&self, value: &Name) -> bool {
        let text = value.as_str();
        match self {
            Self::Int => text.parse::<i64>().is_ok(),
            Self::Float { min, max } => text.parse::<f64>().is_ok_and(|parsed| {
                min.is_none_or(|min| parsed >= min) && max.is_none_or(|max| parsed <= max)
            }),
            Self::Bool => matches!(text, "yes" | "no"),
            Self::Date => {
                !text.is_empty()
                    && text.chars().all(|character| {
                        character.is_ascii_digit() || matches!(character, '.' | '-')
                    })
            }
            Self::ValueSet(_)
            | Self::Enum(_)
            | Self::ContentType(_)
            | Self::Scope(_)
            | Self::LocalisationKey
            | Self::Sprite
            | Self::VariableField
            | Self::Opaque(_) => !text.is_empty(),
        }
    }

    /// `float`/`number` with the optional `min..max` range argument.
    fn float_rule(args: Option<&str>) -> Self {
        let Some((min, max)) = args.and_then(|range| range.split_once("..")) else {
            return Self::Float {
                min: None,
                max: None,
            };
        };
        let (Ok(min), Ok(max)) = (min.trim().parse::<f64>(), max.trim().parse::<f64>()) else {
            return Self::Float {
                min: None,
                max: None,
            };
        };
        Self::Float {
            min: Some(min),
            max: Some(max),
        }
    }

    /// Rule with one bracketed argument; a malformed rule stays [`AtomRule::Opaque`].
    fn named_rule(args: Option<&str>, rule: &Name, make: fn(Name) -> Self) -> Self {
        args.map_or_else(|| Self::Opaque(rule.clone()), |name| make(Name::new(name)))
    }

    /// `<type>` rules and the special families the resolver treats as non-type references.
    fn content_type_rule(base: &str) -> Option<Self> {
        let inner = base.strip_prefix('<')?.strip_suffix('>')?;
        let family = inner.split_once('.').map_or(inner, |(family, _)| family);
        Some(match family {
            "spriteType" | "gfx" => Self::Sprite,
            "localisation" => Self::LocalisationKey,
            "country_tag" => Self::ContentType(Name::new("country_tag_file")),
            other => Self::ContentType(Name::new(other)),
        })
    }
}

/// Structural schema entries that consumers look up by meaning instead of by name.
///
/// Each field holds the table key the schema actually uses (looked up case-insensitively),
/// or `None` when the pinned config does not declare it. `scripted_effect` and
/// `scripted_trigger` refer to the wildcard aliases (`<scripted_effect>`) that make
/// user-defined names valid.
#[derive(Debug, Clone, Default, Eq, PartialEq)]
pub struct WellKnown {
    /// `type[focus]` table key.
    pub focus: Option<Name>,
    /// `type[shared_focus]` table key.
    pub shared_focus: Option<Name>,
    /// `type[idea]` table key.
    pub idea: Option<Name>,
    /// `type[advisor_idea]` table key.
    pub advisor_idea: Option<Name>,
    /// `type[state]` table key.
    pub state: Option<Name>,
    /// `type[event]` table key.
    pub event: Option<Name>,
    /// `type[character]` table key.
    pub character: Option<Name>,
    /// `type[decision]` table key.
    pub decision: Option<Name>,
    /// `type[dynamic_modifier]` table key.
    pub dynamic_modifier: Option<Name>,
    /// `type[technology]` table key.
    pub technology: Option<Name>,
    /// `type[country_tag_file]` table key.
    pub country_tag_file: Option<Name>,
    /// `type[oob]` table key.
    pub oob: Option<Name>,
    /// `type[building]` table key.
    pub building: Option<Name>,
    /// `type[game_rule]` table key.
    pub game_rule: Option<Name>,
    /// `type[event_namespace]` table key.
    pub event_namespace: Option<Name>,
    /// `<scripted_effect>` wildcard alias entry.
    pub scripted_effect: Option<Name>,
    /// `<scripted_trigger>` wildcard alias entry.
    pub scripted_trigger: Option<Name>,
    /// `enum[dlc]` table key.
    pub dlc: Option<Name>,
}

/// Precomputed lookups derived from a [`Schema`].
#[derive(Debug)]
pub struct SchemaIndex {
    scopes: HashMap<Name, ScopeId>,
    /// Scope alias to canonical name, so aliases share one id.
    scope_aliases: HashMap<Name, Name>,
    /// Scope id to every enclosing scope id (`is_subscope_of`, transitively closed).
    super_scopes: HashMap<ScopeId, Vec<ScopeId>>,
    /// Scope id to one canonical scope name, for violation messages.
    scope_names: HashMap<ScopeId, Name>,
    effect_scopes: HashMap<Name, Vec<ScopeSet>>,
    trigger_scopes: HashMap<Name, Vec<ScopeSet>>,
    atoms: HashMap<Name, AtomRule>,
    well_known: WellKnown,
}

impl SchemaIndex {
    /// Derives the index from a schema.
    #[must_use]
    pub fn build(schema: &Schema) -> Self {
        let scope_aliases = scope_aliases(schema);
        let scope_names = collect_scope_names(schema, &scope_aliases);
        let scopes: HashMap<Name, ScopeId> = scope_names
            .iter()
            .take(MAX_SCOPE_IDS)
            .enumerate()
            .filter_map(|(index, name)| {
                // The pinned config has far fewer scopes than the mask can address; any
                // name beyond the cap is simply not interned.
                let id = u8::try_from(index).ok()?;
                Some((Name::new(name.as_str()), ScopeId(id)))
            })
            .collect();
        let names_by_id: HashMap<ScopeId, Name> = scope_names
            .iter()
            .take(MAX_SCOPE_IDS)
            .enumerate()
            .filter_map(|(index, name)| {
                let id = u8::try_from(index).ok()?;
                Some((ScopeId(id), Name::new(name.as_str())))
            })
            .collect();
        let effect_scopes = schema
            .effects
            .iter()
            .map(|(name, overloads)| {
                let sets = overloads
                    .iter()
                    .map(|overload| scope_set(&scopes, &scope_aliases, &overload.scopes))
                    .collect();
                (name.clone(), sets)
            })
            .collect();
        let super_scopes = scope_super_scopes(schema, &scopes, &scope_aliases);
        let trigger_scopes = schema
            .triggers
            .iter()
            .map(|(name, overloads)| {
                let sets = overloads
                    .iter()
                    .map(|overload| scope_set(&scopes, &scope_aliases, &overload.scopes))
                    .collect();
                (name.clone(), sets)
            })
            .collect();
        let mut atoms = HashMap::new();
        for overloads in schema.effects.values() {
            for overload in overloads {
                collect_atoms(&overload.rhs, &mut atoms);
            }
        }
        for overloads in schema.triggers.values() {
            for overload in overloads {
                collect_atoms(&overload.rhs, &mut atoms);
            }
        }
        for definition in schema.types.values() {
            collect_atoms(&definition.rule, &mut atoms);
            for subtype in &definition.subtypes {
                collect_atoms(&subtype.rule, &mut atoms);
            }
        }
        Self {
            scopes,
            scope_aliases,
            super_scopes,
            scope_names: names_by_id,
            effect_scopes,
            trigger_scopes,
            atoms,
            well_known: build_well_known(schema),
        }
    }

    /// Scope id of one scope name, compared case-insensitively with surrounding whitespace
    /// trimmed.
    ///
    /// Aliases share one id (`project`/`special_project`, `unit_leader`/`unitleader`), so a
    /// call annotated with one alias accepts the other. Only single scope aliases have ids;
    /// `any` and union strings such as `{ country state }` return `None`.
    #[must_use]
    pub fn scope_id(&self, name: &str) -> Option<ScopeId> {
        let trimmed = name.trim().to_ascii_lowercase();
        let canonical = self
            .scope_aliases
            .get(trimmed.as_str())
            .map_or(trimmed.as_str(), Name::as_str);
        self.scopes.get(canonical).copied()
    }

    /// Accepted scopes of every overload of an effect, in schema order.
    #[must_use]
    pub fn effect_scopes(&self, name: &str) -> Option<&[ScopeSet]> {
        self.effect_scopes.get(name).map(Vec::as_slice)
    }

    /// Accepted scopes of every overload of a trigger, in schema order.
    #[must_use]
    pub fn trigger_scopes(&self, name: &str) -> Option<&[ScopeSet]> {
        self.trigger_scopes.get(name).map(Vec::as_slice)
    }

    /// True when a call accepting `accepted` is valid in `current` scope.
    ///
    /// A scope also satisfies an accepted scope when it is a sub-scope of it: CWTools marks
    /// `character` as `is_subscope_of = { country }`, so country triggers are valid in a
    /// character block and the scope check must follow the hierarchy instead of requiring
    /// exact equality.
    #[must_use]
    pub fn scope_accepts(&self, accepted: ScopeSet, current: ScopeId) -> bool {
        accepted.contains(current)
            || self
                .super_scopes
                .get(&current)
                .is_some_and(|super_scopes| super_scopes.iter().any(|id| accepted.contains(*id)))
    }

    /// Names of every enclosing scope of `name`, nearest first.
    ///
    /// Empty for an unknown name and for a scope without `is_subscope_of` parents.
    #[must_use]
    pub fn super_scope_names(&self, name: &str) -> Vec<Name> {
        let Some(id) = self.scope_id(name) else {
            return Vec::new();
        };
        self.super_scopes
            .get(&id)
            .map(|ids| {
                ids.iter()
                    .filter_map(|id| self.scope_names.get(id).cloned())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Classified atom rule, or `None` when the schema has no such rule.
    #[must_use]
    pub fn atom(&self, rule: &Name) -> Option<&AtomRule> {
        self.atoms.get(rule)
    }

    /// Names of the structural schema entries consumers depend on.
    #[must_use]
    pub fn well_known(&self) -> &WellKnown {
        &self.well_known
    }
}

/// Lazily built [`SchemaIndex`] attached to [`Schema`].
///
/// The cache is derived data: serde skips it, equality ignores it and clones start empty, so
/// it can never affect JSON, the digest or a comparison.
#[derive(Default)]
pub(crate) struct SchemaCache(OnceCell<SchemaIndex>);

impl SchemaCache {
    /// Returns the cached index, building it from `schema` on first use.
    pub(crate) fn get(&self, schema: &Schema) -> &SchemaIndex {
        self.0.get_or_init(|| SchemaIndex::build(schema))
    }
}

impl Clone for SchemaCache {
    /// Clones start empty so copying a schema never copies derived tables.
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl fmt::Debug for SchemaCache {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("<cached>")
    }
}

impl PartialEq for SchemaCache {
    /// Derived tables never take part in schema equality.
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

impl Eq for SchemaCache {}

/// Splits `rule` into its base name and the bracketed argument, mirroring the resolver.
fn split_rule(rule: &str) -> (&str, Option<&str>) {
    match rule.split_once('[') {
        Some((base, rest)) => (base.trim(), rest.strip_suffix(']').map(str::trim)),
        None => (rule.trim(), None),
    }
}

/// Collects the rule name of every atom shape reachable from `shape`.
fn collect_atoms(shape: &RuleShape, atoms: &mut HashMap<Name, AtomRule>) {
    match shape {
        RuleShape::Atom(rule) => {
            atoms
                .entry(rule.clone())
                .or_insert_with(|| AtomRule::parse(rule));
        }
        RuleShape::Union(variants) => {
            for variant in variants {
                collect_atoms(variant, atoms);
            }
        }
        RuleShape::Block(block) => {
            for field in &block.fields {
                collect_atoms(&field.rhs, atoms);
            }
            for item in &block.items {
                collect_atoms(item, atoms);
            }
        }
    }
}

fn build_well_known(schema: &Schema) -> WellKnown {
    WellKnown {
        focus: type_key(schema, "focus"),
        shared_focus: type_key(schema, "shared_focus"),
        idea: type_key(schema, "idea"),
        advisor_idea: type_key(schema, "advisor_idea"),
        state: type_key(schema, "state"),
        event: type_key(schema, "event"),
        character: type_key(schema, "character"),
        decision: type_key(schema, "decision"),
        dynamic_modifier: type_key(schema, "dynamic_modifier"),
        technology: type_key(schema, "technology"),
        country_tag_file: type_key(schema, "country_tag_file"),
        oob: type_key(schema, "oob"),
        building: type_key(schema, "building"),
        game_rule: type_key(schema, "game_rule"),
        event_namespace: type_key(schema, "event_namespace"),
        scripted_effect: wildcard_key(&schema.effect_wildcards, "scripted_effect"),
        scripted_trigger: wildcard_key(&schema.trigger_wildcards, "scripted_trigger"),
        dlc: enum_key(schema, "dlc"),
    }
}

fn type_key(schema: &Schema, wanted: &str) -> Option<Name> {
    schema
        .types
        .keys()
        .find(|name| name.as_str().eq_ignore_ascii_case(wanted))
        .cloned()
}

fn enum_key(schema: &Schema, wanted: &str) -> Option<Name> {
    schema
        .enums
        .keys()
        .find(|name| name.as_str().eq_ignore_ascii_case(wanted))
        .cloned()
}

fn wildcard_key(names: &[Name], wanted: &str) -> Option<Name> {
    names
        .iter()
        .find(|name| {
            wildcard_inner(name.as_str()).is_some_and(|inner| inner.eq_ignore_ascii_case(wanted))
        })
        .cloned()
}

fn wildcard_inner(name: &str) -> Option<&str> {
    name.trim().strip_prefix('<')?.strip_suffix('>')
}
