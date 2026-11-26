//! Rule matching primitives shared by call and definition checks.
//!
//! CWTools rules are not plain field lists: the same key may be declared several times to
//! describe alternatives (`icon = <spriteType>` and `icon = { ... }`), and some keys are
//! patterns rather than names (`scalar`, `int`, `<idea>`, `alias_name[trigger]`). Matching a
//! script block therefore has to try every declaration of a key and treat wildcard keys as
//! accepting keys generically. Aggregating cardinality per key keeps the "missing field"
//! reports meaningful when alternatives have different occurrence limits.

use tpd_config::{RuleBlock, RuleField, RuleShape, is_wildcard_key, wildcard_key_matches};

/// Whether a declaration accepts an actual script key.
pub(super) fn field_matches_key(field: &RuleField, key: &str) -> bool {
    let pattern = field.key.as_str();
    if is_wildcard_key(pattern) {
        wildcard_key_matches(pattern, key)
    } else {
        pattern.eq_ignore_ascii_case(key)
    }
}

/// Whether any declaration in the block accepts the key.
pub(super) fn block_accepts_key(block: &RuleBlock, key: &str) -> bool {
    block
        .fields
        .iter()
        .any(|field| field_matches_key(field, key))
}

/// Whether any declaration in the shape accepts the key.
pub(super) fn shape_accepts_key(shape: &RuleShape, key: &str) -> bool {
    match shape {
        RuleShape::Block(block) => block_accepts_key(block, key),
        RuleShape::Union(variants) => variants
            .iter()
            .any(|variant| shape_accepts_key(variant, key)),
        RuleShape::Atom(_) => false,
    }
}

/// All declarations in the rule that accept the key, in config order.
pub(super) fn fields_for_key<'a>(block: &'a RuleBlock, key: &str) -> Vec<&'a RuleField> {
    block
        .fields
        .iter()
        .filter(|field| field_matches_key(field, key))
        .collect()
}

/// Whether the rule declares the key literally (used for cardinality checks).
pub(super) fn is_literal_field(field: &RuleField) -> bool {
    !is_wildcard_key(field.key.as_str())
}

/// Cardinality aggregated over alternative declarations of one literal key.
///
/// A key is required only when every alternative requires it; the largest declared maximum
/// is the effective maximum, and an unbounded alternative makes the field unbounded.
pub(super) fn aggregate_cardinality(fields: &[&RuleField]) -> (u32, Option<u32>) {
    let mut min = u32::MAX;
    let mut max: Option<u32> = Some(0);
    for field in fields {
        min = min.min(field.cardinality.min);
        max = match (max, field.cardinality.max) {
            (Some(current), Some(field_max)) => Some(current.max(field_max)),
            _ => None,
        };
    }
    (if min == u32::MAX { 0 } else { min }, max)
}

/// True when an atom is numeric at run time: a literal, a script constant (`@name`) or a
/// variable / event-target reference (`var:name`, `tag.target`).
/// Whether a `random_list` weight is a value the engine can resolve at run time.
///
/// Weights may be numeric literals or script expressions: variables and event targets are
/// written as bare identifiers (vanilla content uses `random_list = { ICE_chance = { ... } }`),
/// and `@constant`, `var:`, dotted scope chains and arithmetic expressions are all accepted.
/// Only keys that cannot be any of those forms are reported.
pub(super) fn numeric_expression(value: &str) -> bool {
    if value.parse::<f64>().is_ok() {
        return true;
    }
    !value.is_empty()
        && value.chars().all(|character| {
            character.is_ascii_alphanumeric()
                || matches!(
                    character,
                    '_' | '.' | ':' | '@' | '^' | '$' | '+' | '-' | '*' | '/' | '%' | '(' | ')'
                )
        })
}

/// Clones a rule with every minimum occurrence relaxed to zero.
///
/// Subtype rules describe fields a definition *may* add (roles, event kinds, joint focus
/// parts), so their requiredness must not create missing-field reports on definitions that
/// do not use that subtype.
pub(super) fn relax_min_shape(shape: &RuleShape) -> RuleShape {
    match shape {
        RuleShape::Atom(rule) => RuleShape::Atom(rule.clone()),
        RuleShape::Union(variants) => {
            RuleShape::Union(variants.iter().map(relax_min_shape).collect())
        }
        RuleShape::Block(block) => {
            let mut relaxed = block.clone();
            for field in &mut relaxed.fields {
                field.cardinality.min = 0;
                field.rhs = relax_min_shape(&field.rhs);
            }
            relaxed.items = block.items.iter().map(relax_min_shape).collect();
            RuleShape::Block(relaxed)
        }
    }
}
