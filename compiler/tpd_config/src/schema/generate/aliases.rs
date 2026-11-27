//! Passes 3 and 4: named aliases and `single_alias` shape expansion.

use std::collections::HashMap;

use tpd_span::Name;

use crate::cwt::{CwtEntry, dlc_for_file};
use crate::schema::{
    EffectOverload, ModifierDef, RuleBlock, RuleField, RuleShape, Schema, Severity, TriggerOverload,
};

use super::shapes::to_rule_shape;
use super::{MAX_SHAPE_DEPTH, cardinality_of};

pub(super) fn handle_alias(entry: &CwtEntry, schema: &mut Schema) {
    let (Some(namespace), Some(name)) = (entry.namespace.as_deref(), entry.name.as_deref()) else {
        return;
    };
    if name.starts_with('<') {
        match namespace {
            "effect" => schema.effect_wildcards.push(Name::new(name)),
            "trigger" => schema.trigger_wildcards.push(Name::new(name)),
            _ => {}
        }
        return;
    }
    let loc = entry.loc.clone();
    let requires_dlc = dlc_for_file(entry.loc.file.as_str()).map(Name::new);
    match namespace {
        "effect" => {
            let overload = EffectOverload {
                scopes: entry.annotations.scope_list(),
                scope_out: entry.annotations.push_scope(),
                rhs: to_rule_shape(&entry.value, 0),
                cardinality: cardinality_of(&entry.annotations),
                severity: Severity::from_token(entry.annotations.severity()),
                requires_dlc,
                docs: entry.annotations.docs.clone(),
                loc,
            };
            push_unique(schema.effects.entry(Name::new(name)).or_default(), overload);
        }
        "trigger" => {
            let overload = TriggerOverload {
                scopes: entry.annotations.scope_list(),
                scope_out: entry.annotations.push_scope(),
                rhs: to_rule_shape(&entry.value, 0),
                cardinality: cardinality_of(&entry.annotations),
                severity: Severity::from_token(entry.annotations.severity()),
                requires_dlc,
                docs: entry.annotations.docs.clone(),
                loc,
            };
            push_unique(
                schema.triggers.entry(Name::new(name)).or_default(),
                overload,
            );
        }
        "modifier" => {
            schema
                .modifiers
                .entry(Name::new(name))
                .or_insert_with(|| ModifierDef {
                    category: Name::new("unknown"),
                    scopes: entry.annotations.scope_list(),
                    loc,
                });
        }
        _ => {}
    }
}

pub(super) fn expand_alias_shape(
    shape: &RuleShape,
    aliases: &HashMap<Name, RuleShape>,
    depth: usize,
) -> RuleShape {
    if depth > MAX_SHAPE_DEPTH {
        return shape.clone();
    }
    match shape {
        RuleShape::Atom(rule) => {
            if let Some(alias_name) = single_alias_reference(rule.as_str())
                && let Some(alias) = aliases.get(alias_name)
            {
                return expand_alias_shape(alias, aliases, depth.saturating_add(1));
            }
            shape.clone()
        }
        RuleShape::Union(shapes) => RuleShape::Union(
            shapes
                .iter()
                .map(|shape| expand_alias_shape(shape, aliases, depth.saturating_add(1)))
                .collect(),
        ),
        RuleShape::Block(block) => RuleShape::Block(RuleBlock {
            fields: block
                .fields
                .iter()
                .map(|field| RuleField {
                    key: field.key.clone(),
                    rhs: expand_alias_shape(&field.rhs, aliases, depth.saturating_add(1)),
                    cardinality: field.cardinality,
                    severity: field.severity,
                    scope: field.scope.clone(),
                })
                .collect(),
            items: block
                .items
                .iter()
                .map(|shape| expand_alias_shape(shape, aliases, depth.saturating_add(1)))
                .collect(),
        }),
    }
}

pub(super) fn single_alias_reference(rule: &str) -> Option<&str> {
    let rest = rule
        .strip_prefix("single_alias_right[")
        .or_else(|| rule.strip_prefix("single_alias_left["))
        .or_else(|| rule.strip_prefix("single_alias["))?;
    rest.strip_suffix(']').map(str::trim)
}

fn push_unique<T: PartialEq>(items: &mut Vec<T>, value: T) {
    if !items.contains(&value) {
        items.push(value);
    }
}
