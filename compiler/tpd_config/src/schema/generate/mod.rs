//! Conversion from a loaded CWTools database into schema tables.

mod aliases;
mod base;
mod builder;
mod merge;
mod modifiers;
mod shapes;
mod types;

use tpd_span::Name;

use crate::cwt::{Annotations, CwtBlock, CwtDatabase, CwtValue};
use crate::schema::{Cardinality, Provenance, Schema};

use builder::SchemaBuilder;

/// Maximum recursion depth when converting rule bodies.
const MAX_SHAPE_DEPTH: usize = 32;

/// Generates schema tables from a loaded CWTools config database.
///
/// Output order and the resulting JSON are deterministic for a given database and
/// provenance.
#[must_use]
pub fn generate(database: &CwtDatabase, provenance: Provenance) -> Schema {
    let mut builder = SchemaBuilder::new(provenance);
    builder.collect_base_tables(database);
    builder.collect_modifiers(database);
    builder.collect_aliases(database);
    builder.expand_single_aliases(database);
    let mut schema = builder.finish(database);
    collect_enum_literals(&mut schema);
    schema
}

/// Records literal atoms declared beside an enum rule for the same key.
///
/// CWTools configs spell alternatives as repeated keys: `phase = enum[phases]` next to
/// `phase = no` means the atom `no` is a keyword alternative, not a `phases` member. The
/// mapper is global because rule shapes are shared, and reference collection only uses it to
/// avoid reporting those keywords as enum values.
fn collect_enum_literals(schema: &mut Schema) {
    let mut literals: std::collections::BTreeMap<Name, std::collections::BTreeSet<Name>> =
        std::collections::BTreeMap::new();
    let effects = schema
        .effects
        .values()
        .flatten()
        .map(|overload| &overload.rhs);
    let triggers = schema
        .triggers
        .values()
        .flatten()
        .map(|overload| &overload.rhs);
    let types = schema.types.values().map(|type_def| &type_def.rule);
    let subtypes = schema
        .types
        .values()
        .flat_map(|type_def| type_def.subtypes.iter())
        .map(|subtype| &subtype.rule);
    for shape in effects.chain(triggers).chain(types).chain(subtypes) {
        collect_literals_from_shape(shape, &mut literals);
    }
    schema.enum_literals = literals;
}

fn collect_literals_from_shape(
    shape: &crate::schema::RuleShape,
    literals: &mut std::collections::BTreeMap<Name, std::collections::BTreeSet<Name>>,
) {
    match shape {
        crate::schema::RuleShape::Atom(_) => {}
        crate::schema::RuleShape::Union(variants) => {
            for variant in variants {
                collect_literals_from_shape(variant, literals);
            }
        }
        crate::schema::RuleShape::Block(block) => {
            // Group declarations by key (case-insensitive like rule matching).
            let mut by_key: std::collections::HashMap<String, Vec<&crate::schema::RuleField>> =
                std::collections::HashMap::new();
            for field in &block.fields {
                by_key
                    .entry(field.key.as_str().to_ascii_lowercase())
                    .or_default()
                    .push(field);
            }
            for fields in by_key.values() {
                let enums: Vec<Name> = fields
                    .iter()
                    .filter_map(|field| enum_atom(&field.rhs))
                    .collect();
                if enums.is_empty() {
                    continue;
                }
                for field in fields {
                    if let Some(literal) = literal_atom(&field.rhs) {
                        for enum_name in &enums {
                            literals
                                .entry(enum_name.clone())
                                .or_default()
                                .insert(literal.clone());
                        }
                    }
                }
            }
            for field in &block.fields {
                collect_literals_from_shape(&field.rhs, literals);
            }
            for item in &block.items {
                collect_literals_from_shape(item, literals);
            }
        }
    }
}

fn enum_atom(shape: &crate::schema::RuleShape) -> Option<Name> {
    let crate::schema::RuleShape::Atom(rule) = shape else {
        return None;
    };
    let inner = rule
        .as_str()
        .strip_prefix("enum[")?
        .strip_suffix(']')?
        .trim();
    (!inner.is_empty()).then(|| Name::new(inner))
}

fn literal_atom(shape: &crate::schema::RuleShape) -> Option<&Name> {
    let crate::schema::RuleShape::Atom(rule) = shape else {
        return None;
    };
    let text = rule.as_str();
    if text.is_empty() || text.contains('[') || text.contains('<') {
        return None;
    }
    // Base rule words are value types, not literal alternatives.
    let base_type = matches!(
        text,
        "scalar"
            | "int"
            | "float"
            | "bool"
            | "date"
            | "localisation"
            | "localisation_inline"
            | "spriteType"
    );
    (!base_type).then_some(rule)
}

fn block_of(value: &CwtValue) -> Option<&CwtBlock> {
    value.as_block()
}

fn atom_field(block: &CwtBlock, key: &str) -> Option<Name> {
    block.field(key).and_then(|field| atom_string(&field.value))
}

fn atom_string(value: &CwtValue) -> Option<Name> {
    let atom = match value {
        CwtValue::Atom(atom) => atom,
        CwtValue::Union(atoms) => atoms.first()?,
        CwtValue::Block(_) => return None,
    };
    let normalized = normalize_atom(atom);
    (!normalized.is_empty()).then_some(normalized)
}

fn block_atoms(value: &CwtValue, key: &str) -> Vec<Name> {
    value
        .as_block()
        .and_then(|block| block.field(key))
        .map_or_else(Vec::new, |field| non_empty(atoms_of(&field.value)))
}

fn atoms_of(value: &CwtValue) -> Vec<Name> {
    value.atoms().iter().map(normalize_atom).collect()
}

fn normalize_atom(atom: &Name) -> Name {
    Name::new(crate::cwt::unquote(atom.as_str()))
}

fn non_empty(names: Vec<Name>) -> Vec<Name> {
    names.into_iter().filter(|name| !name.is_empty()).collect()
}

fn cardinality_of(annotations: &Annotations) -> Cardinality {
    let (min, max) = annotations.cardinality();
    Cardinality { min, max }
}
