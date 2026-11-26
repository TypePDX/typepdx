//! Ordered generation passes and final schema statistics.

use std::collections::HashMap;

use tpd_span::Name;

use crate::cwt::{CwtDatabase, CwtEntryKind, CwtValue};
use crate::schema::{Provenance, RuleShape, Schema, SchemaStats};

use super::aliases::{expand_alias_shape, handle_alias, single_alias_reference};
use super::base::{
    build_complex_enum, insert_type, parse_enums_block, parse_links, parse_modifier_categories,
    parse_scopes, parse_types_block, parse_values_block,
};
use super::merge::{derive_skip_root_rules, merge_nested_type_fragments, merge_type_fragments};
use super::modifiers::parse_modifiers;
use super::shapes::to_rule_shape;
use super::{atoms_of, block_of, non_empty};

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
                        self.schema
                            .complex_enums
                            .entry(name.clone())
                            .or_default()
                            .push(build_complex_enum(block, entry.loc.clone()));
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
        derive_skip_root_rules(database, &mut self.schema);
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
        // Content types may be declared as a single_alias reference
        // (`sp_prototype_reward = single_alias_right[sp_proto_reward]`): replace the empty
        // placeholder rule with the alias body.
        for entry in &database.entries {
            let key = entry.name.as_ref().unwrap_or(&entry.key);
            let Some(type_def) = self.schema.types.get_mut(key) else {
                continue;
            };
            if !rule_is_empty(&type_def.rule) {
                continue;
            }
            let CwtValue::Atom(atom) = &entry.value else {
                continue;
            };
            let Some(alias_name) = single_alias_reference(atom.as_str()) else {
                continue;
            };
            let Some(alias) = aliases.get(alias_name) else {
                continue;
            };
            type_def.rule = expand_alias_shape(alias, &aliases, 0);
        }
        // Expand nested single_alias references inside type and subtype rules.
        for type_def in self.schema.types.values_mut() {
            type_def.rule = expand_alias_shape(&type_def.rule, &aliases, 0);
            for subtype in &mut type_def.subtypes {
                subtype.rule = expand_alias_shape(&subtype.rule, &aliases, 0);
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

fn rule_is_empty(shape: &RuleShape) -> bool {
    matches!(shape, RuleShape::Block(block) if block.fields.is_empty() && block.items.is_empty())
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
