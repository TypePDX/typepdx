//! Per-key argument roles read from CWTools effect/trigger signatures.
//!
//! A call's block is not uniformly an effect or trigger block: the signature says which
//! argument keys carry effects, which carry triggers and which are plain data. Lowering
//! collects that mapping once per call and uses it to pick the child context.

use std::collections::HashMap;

use tpd_config::RuleShape;
use tpd_span::Name;

use crate::context::Context;
use crate::keywords::is_weight_container;

/// Argument roles of one effect/trigger block.
pub(crate) struct BlockShapeInfo {
    /// Context implied by each argument key.
    pub(crate) roles: HashMap<Name, Context>,
    /// Context for keys without an explicit role.
    pub(crate) default_context: Context,
}

pub(crate) fn collect_block_info(shape: &RuleShape, info: &mut BlockShapeInfo) {
    match shape {
        RuleShape::Atom(rule) => {
            info.default_context = if rule.as_str().contains("effect_clause") {
                Context::Effect
            } else if rule.as_str().contains("trigger_clause") {
                Context::Trigger
            } else {
                Context::Data
            };
        }
        RuleShape::Union(variants) => {
            for variant in variants {
                collect_block_info(variant, info);
            }
        }
        RuleShape::Block(block) => {
            let mut any_role = false;
            for field in &block.fields {
                if let Some(role) = role_of_shape(&field.rhs) {
                    any_role = true;
                    info.roles.entry(field.key.clone()).or_insert(role);
                }
                if field.key.as_str().starts_with('<') {
                    info.default_context = Context::Data;
                }
            }
            // A signature block with no effect/trigger arguments is a data record
            // (e.g. `check_variable`, `set_politics`, `set_technology`).
            if !block.fields.is_empty() && !any_role {
                info.default_context = Context::Data;
            }
        }
    }
}

fn role_of_shape(shape: &RuleShape) -> Option<Context> {
    match shape {
        RuleShape::Atom(rule) => {
            let text = rule.as_str();
            if text.contains("alias_name[effect")
                || text.contains("alias_match_left[effect")
                || text.contains("effect_clause")
            {
                Some(Context::Effect)
            } else if text.contains("alias_name[trigger")
                || text.contains("alias_match_left[trigger")
                || text.contains("trigger_clause")
            {
                Some(Context::Trigger)
            } else {
                None
            }
        }
        RuleShape::Union(variants) => variants.iter().find_map(role_of_shape),
        RuleShape::Block(block) => block
            .fields
            .iter()
            .find_map(|field| role_of_shape(&field.rhs))
            .or_else(|| block.items.iter().find_map(role_of_shape)),
    }
}

/// True for a numeric weight key inside a weight container (and not the container itself).
pub(crate) fn is_weight_entry(lookup: &str, parent_key: Option<&str>) -> bool {
    lookup.chars().all(|character| character.is_ascii_digit())
        && parent_key.is_some_and(is_weight_container)
}
