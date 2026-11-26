//! Merging rule fragments into the types they extend.

use tpd_span::Name;

use crate::cwt::{CwtDatabase, CwtEntryKind};
use crate::schema::{RuleBlock, RuleField, RuleShape, Schema};

use super::shapes::block_shape;
use super::{block_of, types::type_rule_and_subtypes};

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
                    .map(|candidate| {
                        // A nested fragment is one spelling of the body (CWTools repeats
                        // `focus = { ... }` for alternative focus shapes), so fields it
                        // contributes are not required by every body and must not turn
                        // into missing-field diagnostics.
                        let mut field = candidate.clone();
                        field.cardinality.min = 0;
                        field
                    })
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
        let Some(target) = fragment_type_name(schema, entry.key.as_str()) else {
            continue;
        };
        let Some(type_def) = schema.types.get_mut(&target) else {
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

/// Derives definition-body rules for types whose definitions are located through
/// `skip_root_key`.
///
/// `type[idea]` declares `skip_root_key = { ideas any }`: an idea definition is any block
/// inside the `ideas` block. The wildcard entries in `ideas.cwt`
/// (`<idea_category.no_slot> = { scalar = { ... } }`) carry the body fields, so the body
/// rule is the block value of the wildcard entry. Without this pass the body rule stays
/// empty and every field of every definition is reported as unknown.
pub(super) fn derive_skip_root_rules(database: &CwtDatabase, schema: &mut Schema) {
    let mut derived: Vec<(Name, RuleBlock)> = Vec::new();
    for (name, type_def) in &schema.types {
        if !rule_is_empty(&type_def.rule) {
            continue;
        }
        let Some((first, rest)) = type_def.skip_root_keys.split_first() else {
            continue;
        };
        let Some(entry) = database
            .entries
            .iter()
            .find(|entry| entry.kind == CwtEntryKind::Block && entry.key == *first)
        else {
            continue;
        };
        let Some(block) = block_of(&entry.value) else {
            continue;
        };
        let mut containers: Vec<RuleBlock> = vec![block_shape(block, 0)];
        for key in rest {
            let mut next: Vec<RuleBlock> = Vec::new();
            for container in &containers {
                if key.as_str() == "any" {
                    for field in &container.fields {
                        if let RuleShape::Block(inner) = &field.rhs {
                            next.push(inner.clone());
                        }
                    }
                    for item in &container.items {
                        if let RuleShape::Block(inner) = item {
                            next.push(inner.clone());
                        }
                    }
                } else {
                    for field in &container.fields {
                        if field.key.as_str().eq_ignore_ascii_case(key.as_str())
                            && let RuleShape::Block(inner) = &field.rhs
                        {
                            next.push(inner.clone());
                        }
                    }
                }
            }
            containers = next;
        }
        let mut fields: Vec<RuleField> = Vec::new();
        let mut items: Vec<RuleShape> = Vec::new();
        for container in &containers {
            for field in &container.fields {
                if let RuleShape::Block(inner) = &field.rhs {
                    fields.extend(inner.fields.iter().cloned());
                    items.extend(inner.items.iter().cloned());
                }
            }
        }
        if !fields.is_empty() || !items.is_empty() {
            derived.push((name.clone(), RuleBlock { fields, items }));
        }
    }
    for (name, block) in derived {
        if let Some(type_def) = schema.types.get_mut(&name) {
            type_def.rule = RuleShape::Block(block);
        }
    }
}

fn rule_is_empty(shape: &RuleShape) -> bool {
    match shape {
        RuleShape::Block(block) => block.fields.is_empty() && block.items.is_empty(),
        RuleShape::Atom(_) | RuleShape::Union(_) => false,
    }
}

/// Maps a top-level rule block to the content type it describes.
///
/// Most blocks carry the exact type name; a few CWTools fragments use a prefixed spelling
/// (`style` describes `focus_style`). When no exact type exists, accept a unique type whose
/// name ends with `_<key>` and whose rule is still empty.
fn fragment_type_name(schema: &Schema, key: &str) -> Option<Name> {
    if schema.types.contains_key(key) {
        return Some(Name::new(key));
    }
    let suffix = format!("_{key}");
    let mut candidates = schema
        .types
        .iter()
        .filter(|(_, definition)| rule_is_empty(&definition.rule))
        .filter(|(name, _)| name.as_str().ends_with(&suffix));
    let (name, _) = candidates.next()?;
    if candidates.next().is_some() {
        return None;
    }
    Some(name.clone())
}
