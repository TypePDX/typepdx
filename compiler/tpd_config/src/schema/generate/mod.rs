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
    builder.finish(database)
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
