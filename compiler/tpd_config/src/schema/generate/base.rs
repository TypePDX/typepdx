//! Pass 1: base tables parsed directly from top-level entries.

use crate::cwt::{CwtEntry, bracket_parts};
use crate::schema::{ComplexEnumDef, LinkDef, Schema, ScopeDef};

use super::types::build_type;
use super::{atom_field, atoms_of, block_atoms, block_of, non_empty, normalize_atom};

pub(super) fn parse_modifier_categories(entry: &CwtEntry, schema: &mut Schema) {
    let Some(block) = block_of(&entry.value) else {
        return;
    };
    for field in block.fields() {
        let name = normalize_atom(&field.key);
        let scopes = block_atoms(&field.value, "supported_scopes");
        schema.modifier_categories.insert(name, scopes);
    }
}

pub(super) fn parse_scopes(entry: &CwtEntry, schema: &mut Schema) {
    let Some(block) = block_of(&entry.value) else {
        return;
    };
    for field in block.fields() {
        let name = normalize_atom(&field.key);
        let aliases = block_atoms(&field.value, "aliases");
        let is_subscope_of = block_atoms(&field.value, "is_subscope_of");
        let loc = entry.loc.clone();
        schema.scopes.insert(
            name.clone(),
            ScopeDef {
                name,
                aliases,
                is_subscope_of,
                loc,
            },
        );
    }
}

pub(super) fn parse_links(entry: &CwtEntry, schema: &mut Schema) {
    let Some(block) = block_of(&entry.value) else {
        return;
    };
    for field in block.fields() {
        let name = normalize_atom(&field.key);
        let Some(body) = block_of(&field.value) else {
            continue;
        };
        schema.links.insert(
            name,
            LinkDef {
                desc: atom_field(body, "desc"),
                input_scopes: block_atoms(&field.value, "input_scopes"),
                output_scope: atom_field(body, "output_scope"),
                prefix: atom_field(body, "prefix"),
                data_source: atom_field(body, "data_source"),
                loc: Some(entry.loc.clone()),
            },
        );
    }
}

pub(super) fn parse_enums_block(entry: &CwtEntry, schema: &mut Schema) {
    let Some(block) = block_of(&entry.value) else {
        return;
    };
    for field in block.fields() {
        let (prefix, inner) = bracket_parts(field.key.as_str());
        let Some(name) = inner else {
            continue;
        };
        match prefix.as_str() {
            "enum" => {
                schema.enums.insert(name, non_empty(atoms_of(&field.value)));
            }
            "complex_enum" => {
                if let Some(body) = block_of(&field.value) {
                    schema
                        .complex_enums
                        .entry(name)
                        .or_default()
                        .push(build_complex_enum(body, entry.loc.clone()));
                }
            }
            _ => {}
        }
    }
}

/// Parses a `complex_enum[...]` body, keeping the value-locating rule when the config
/// provides one.
pub(super) fn build_complex_enum(
    body: &crate::cwt::CwtBlock,
    loc: crate::schema::SourceLoc,
) -> ComplexEnumDef {
    ComplexEnumDef {
        path: atom_field(body, "path").unwrap_or_default(),
        start_from_root: atom_field(body, "start_from_root").is_some_and(|value| value == "yes"),
        path_file: atom_field(body, "path_file"),
        path_extension: atom_field(body, "path_extension"),
        name_rule: body
            .field("name")
            .map(|field| super::shapes::to_rule_shape(&field.value, 0)),
        loc,
    }
}

pub(super) fn parse_values_block(entry: &CwtEntry, schema: &mut Schema) {
    let Some(block) = block_of(&entry.value) else {
        return;
    };
    for field in block.fields() {
        let (prefix, inner) = bracket_parts(field.key.as_str());
        if prefix == "value"
            && let Some(name) = inner
        {
            schema
                .values
                .insert(name, non_empty(atoms_of(&field.value)));
        }
    }
}

pub(super) fn parse_types_block(entry: &CwtEntry, schema: &mut Schema) {
    let Some(block) = block_of(&entry.value) else {
        return;
    };
    for field in block.fields() {
        let (prefix, inner) = bracket_parts(field.key.as_str());
        if prefix == "type"
            && let Some(name) = inner
        {
            let type_def = build_type(name, &field.annotations, &field.value, entry.loc.clone());
            schema.types.insert(type_def.name.clone(), type_def);
        }
    }
}

pub(super) fn insert_type(entry: &CwtEntry, schema: &mut Schema) {
    let Some(name) = &entry.name else {
        return;
    };
    let type_def = build_type(
        name.clone(),
        &entry.annotations,
        &entry.value,
        entry.loc.clone(),
    );
    schema.types.insert(type_def.name.clone(), type_def);
}
