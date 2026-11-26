//! Merging rule fragments into the types they extend.

use tpd_span::Name;

use crate::cwt::{CwtDatabase, CwtEntryKind};
use crate::schema::{RuleField, RuleShape, Schema};

use super::block_of;
use super::types::type_rule_and_subtypes;

/// Merges nested rule fragments: `focus_tree = { focus = { x = int } }` contributes the
/// `x`/`y` fields to the `focus` type.
pub(super) fn merge_nested_type_fragments(schema: &mut Schema) {
    for _ in 0..8 {
        let mut additions: Vec<(Name, Vec<RuleField>)> = Vec::new();
        let names: Vec<Name> = schema.types.keys().cloned().collect();
        for parent in &names {
            let Some(RuleShape::Block(block)) = schema.types.get(parent).map(|def| &def.rule)
            else {
                continue;
            };
            for field in &block.fields {
                let RuleShape::Block(inner) = &field.rhs else {
                    continue;
                };
                let Some(target) = schema.types.get(&field.key) else {
                    continue;
                };
                let RuleShape::Block(existing) = &target.rule else {
                    continue;
                };
                let have: std::collections::HashSet<&str> = existing
                    .fields
                    .iter()
                    .map(|field| field.key.as_str())
                    .collect();
                let extra: Vec<RuleField> = inner
                    .fields
                    .iter()
                    .filter(|candidate| !have.contains(candidate.key.as_str()))
                    .cloned()
                    .collect();
                if !extra.is_empty() {
                    additions.push((field.key.clone(), extra));
                }
            }
        }
        if additions.is_empty() {
            break;
        }
        for (target, extra) in additions {
            let Some(RuleShape::Block(block)) =
                schema.types.get_mut(&target).map(|def| &mut def.rule)
            else {
                continue;
            };
            for field in extra {
                if !block
                    .fields
                    .iter()
                    .any(|existing| existing.key == field.key)
                {
                    block.fields.push(field);
                }
            }
        }
    }
}

/// Merges top-level rule fragments (`event = { subtype[...] = ... }`) into their type.
pub(super) fn merge_type_fragments(database: &CwtDatabase, schema: &mut Schema) {
    for entry in database.entries_of_kind(CwtEntryKind::Block) {
        let Some(block) = block_of(&entry.value) else {
            continue;
        };
        let Some(type_def) = schema.types.get_mut(&entry.key) else {
            continue;
        };
        let (fragment, subtypes) = type_rule_and_subtypes(block, &[]);
        let RuleShape::Block(fragment) = fragment else {
            continue;
        };
        if let RuleShape::Block(existing) = &mut type_def.rule {
            existing.fields.extend(fragment.fields);
            existing.items.extend(fragment.items);
        } else {
            type_def.rule = RuleShape::Block(fragment);
        }
        for subtype in subtypes {
            if let Some(existing) = type_def
                .subtypes
                .iter_mut()
                .find(|existing| existing.name == subtype.name)
            {
                if let (RuleShape::Block(existing_rule), RuleShape::Block(extra)) =
                    (&mut existing.rule, &subtype.rule)
                {
                    existing_rule.fields.extend(extra.fields.clone());
                    existing_rule.items.extend(extra.items.clone());
                }
                if existing.type_key_filter.is_empty() {
                    existing.type_key_filter = subtype.type_key_filter;
                }
                if existing.push_scope.is_none() {
                    existing.push_scope = subtype.push_scope;
                }
            } else {
                type_def.subtypes.push(subtype);
            }
        }
    }
}
