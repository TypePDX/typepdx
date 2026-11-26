//! Ordered generation passes and final schema statistics.

use std::collections::HashMap;

use tpd_span::Name;

use crate::cwt::{CwtDatabase, CwtEntryKind};
use crate::schema::{ComplexEnumDef, Provenance, RuleShape, Schema, SchemaStats};

use super::aliases::{expand_alias_shape, handle_alias};
use super::base::{
    insert_type, parse_enums_block, parse_links, parse_modifier_categories, parse_scopes,
    parse_types_block, parse_values_block,
};
use super::merge::{merge_nested_type_fragments, merge_type_fragments};
use super::modifiers::parse_modifiers;
use super::shapes::to_rule_shape;
use super::{atom_field, atoms_of, block_of, non_empty};

/// Explicit staged builder: each pass reads only tables produced by earlier passes.
pub(super) struct SchemaBuilder {
    schema: Schema,
}

impl SchemaBuilder {
    pub(super) fn new(provenance: Provenance) -> Self {
        Self {
            schema: Schema::new(provenance),
        }
    }

    /// Pass 1: categories, scopes, links, enums, value sets and content types.
    pub(super) fn collect_base_tables(&mut self, database: &CwtDatabase) {
        for entry in &database.entries {
            match entry.kind {
                CwtEntryKind::Block => match entry.key.as_str() {
                    "modifier_categories" => parse_modifier_categories(entry, &mut self.schema),
                    "scopes" => parse_scopes(entry, &mut self.schema),
                    "links" => parse_links(entry, &mut self.schema),
                    "enums" => parse_enums_block(entry, &mut self.schema),
                    "values" => parse_values_block(entry, &mut self.schema),
                    "types" => parse_types_block(entry, &mut self.schema),
                    _ => {}
                },
                CwtEntryKind::Type => insert_type(entry, &mut self.schema),
                CwtEntryKind::Enum => {
                    if let Some(name) = &entry.name {
                        self.schema
                            .enums
                            .insert(name.clone(), non_empty(atoms_of(&entry.value)));
                    }
                }
                CwtEntryKind::Value => {
                    if let Some(name) = &entry.name {
                        self.schema
                            .values
                            .insert(name.clone(), non_empty(atoms_of(&entry.value)));
                    }
                }
                CwtEntryKind::ComplexEnum => {
                    if let Some(name) = &entry.name
                        && let Some(block) = block_of(&entry.value)
                    {
                        self.schema.complex_enums.insert(
                            name.clone(),
                            ComplexEnumDef {
                                path: atom_field(block, "path").unwrap_or_default(),
                                start_from_root: atom_field(block, "start_from_root")
                                    .is_some_and(|value| value == "yes"),
                                loc: entry.loc.clone(),
                            },
                        );
                    }
                }
                CwtEntryKind::Alias
                | CwtEntryKind::ValueSet
                | CwtEntryKind::Subtype
                | CwtEntryKind::SingleAlias
                | CwtEntryKind::Other => {}
            }
        }
        merge_type_fragments(database, &mut self.schema);
        merge_nested_type_fragments(&mut self.schema);
    }

    /// Pass 2: modifiers need the category scope lists from pass 1.
    pub(super) fn collect_modifiers(&mut self, database: &CwtDatabase) {
        for entry in database.entries_of_kind(CwtEntryKind::Block) {
            if entry.key == "modifiers" {
                parse_modifiers(entry, &mut self.schema);
            }
        }
    }

    /// Pass 3: effect, trigger and modifier aliases.
    pub(super) fn collect_aliases(&mut self, database: &CwtDatabase) {
        for entry in database.entries_of_kind(CwtEntryKind::Alias) {
            handle_alias(entry, &mut self.schema);
        }
    }

    /// Pass 4: resolve `single_alias[...]` references inside argument shapes.
    pub(super) fn expand_single_aliases(&mut self, database: &CwtDatabase) {
        let mut aliases: HashMap<Name, RuleShape> = HashMap::new();
        for entry in database.entries_of_kind(CwtEntryKind::SingleAlias) {
            if let Some(name) = &entry.name {
                aliases
                    .entry(name.clone())
                    .or_insert_with(|| to_rule_shape(&entry.value, 0));
            }
        }
        if aliases.is_empty() {
            return;
        }
        for overloads in self.schema.effects.values_mut() {
            for overload in overloads {
                overload.rhs = expand_alias_shape(&overload.rhs, &aliases, 0);
            }
        }
        for overloads in self.schema.triggers.values_mut() {
            for overload in overloads {
                overload.rhs = expand_alias_shape(&overload.rhs, &aliases, 0);
            }
        }
    }

    pub(super) fn finish(mut self, database: &CwtDatabase) -> Schema {
        self.schema.effect_wildcards.sort();
        self.schema.effect_wildcards.dedup();
        self.schema.trigger_wildcards.sort();
        self.schema.trigger_wildcards.dedup();
        let cardinalities = self
            .schema
            .effects
            .values()
            .flatten()
            .map(|overload| count_cardinalities(&overload.rhs))
            .sum::<usize>()
            + self
                .schema
                .triggers
                .values()
                .flatten()
                .map(|overload| count_cardinalities(&overload.rhs))
                .sum::<usize>()
            + self
                .schema
                .types
                .values()
                .map(|type_def| {
                    count_cardinalities(&type_def.rule)
                        + type_def
                            .subtypes
                            .iter()
                            .map(|subtype| count_cardinalities(&subtype.rule))
                            .sum::<usize>()
                })
                .sum::<usize>();
        let subtypes = self
            .schema
            .types
            .values()
            .map(|type_def| type_def.subtypes.len())
            .sum();
        self.schema.stats = SchemaStats {
            cwt_files: database.files.len(),
            cwt_entries: database.entries.len(),
            effects: self.schema.effects.len(),
            effect_overloads: self.schema.effects.values().map(Vec::len).sum(),
            triggers: self.schema.triggers.len(),
            trigger_overloads: self.schema.triggers.values().map(Vec::len).sum(),
            modifiers: self.schema.modifiers.len(),
            modifier_categories: self.schema.modifier_categories.len(),
            scopes: self.schema.scopes.len(),
            types: self.schema.types.len(),
            enums: self.schema.enums.len(),
            values: self.schema.values.len(),
            cardinalities,
            subtypes,
            complex_enums: self.schema.complex_enums.len(),
            links: self.schema.links.len(),
        };
        self.schema
    }
}

fn count_cardinalities(shape: &RuleShape) -> usize {
    match shape {
        RuleShape::Atom(_) => 0,
        RuleShape::Union(variants) => variants.iter().map(count_cardinalities).sum(),
        RuleShape::Block(block) => {
            let explicit = block
                .fields
                .iter()
                .filter(|field| field.cardinality.min != 0 || field.cardinality.max.is_some())
                .count();
            explicit
                + block
                    .fields
                    .iter()
                    .map(|field| count_cardinalities(&field.rhs))
                    .sum::<usize>()
                + block.items.iter().map(count_cardinalities).sum::<usize>()
        }
    }
}
