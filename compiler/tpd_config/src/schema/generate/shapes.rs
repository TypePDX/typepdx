//! Conversion from CWT value trees to rule shapes.

use tpd_span::Name;

use crate::cwt::{CwtBlock, CwtItem, CwtValue};
use crate::schema::{FieldScope, RuleBlock, RuleField, RuleShape, Severity};

use super::{MAX_SHAPE_DEPTH, cardinality_of, normalize_atom};

pub(super) fn to_rule_shape(value: &CwtValue, depth: usize) -> RuleShape {
    if depth > MAX_SHAPE_DEPTH {
        return RuleShape::Atom(Name::new("<too-deep>"));
    }
    match value {
        CwtValue::Atom(atom) => RuleShape::Atom(normalize_atom(atom)),
        CwtValue::Union(atoms) => RuleShape::Union(
            atoms
                .iter()
                .map(|atom| RuleShape::Atom(normalize_atom(atom)))
                .collect(),
        ),
        CwtValue::Block(block) => RuleShape::Block(block_shape(block, depth)),
    }
}

pub(super) fn block_shape(block: &CwtBlock, depth: usize) -> RuleBlock {
    let mut fields = Vec::new();
    let mut items = Vec::new();
    for item in &block.items {
        match item {
            CwtItem::Field(field) => fields.push(RuleField {
                key: normalize_atom(&field.key),
                rhs: to_rule_shape(&field.value, depth.saturating_add(1)),
                cardinality: cardinality_of(&field.annotations),
                severity: Severity::from_token(field.annotations.severity()),
                scope: FieldScope {
                    push: field.annotations.push_scope(),
                    replace: field.annotations.replace_scope(),
                },
            }),
            CwtItem::Atom(atom) => items.push(RuleShape::Atom(normalize_atom(atom))),
            CwtItem::Block(nested) => items.push(RuleShape::Block(block_shape(
                nested,
                depth.saturating_add(1),
            ))),
        }
    }
    RuleBlock { fields, items }
}
