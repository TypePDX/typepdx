//! Content-type definitions: structural keys, definition rules and subtypes.

use tpd_span::Name;

use crate::cwt::{Annotations, CwtBlock, CwtItem, CwtValue};
use crate::schema::{
    FieldScope, RuleBlock, RuleField, RuleShape, Severity, SourceLoc, TypeDef, TypeSubtype,
};

use super::shapes::{block_shape, to_rule_shape};
use super::{atom_field, atoms_of, block_of, cardinality_of, normalize_atom};

pub(super) fn build_type(
    name: Name,
    annotations: &Annotations,
    value: &CwtValue,
    loc: SourceLoc,
) -> TypeDef {
    let block = block_of(value);
    let field = |key: &str| block.and_then(|block| atom_field(block, key));
    let (rule, subtypes) = block
        .map(|block| type_rule_and_subtypes(block, STRUCTURAL_TYPE_KEYS))
        .unwrap_or_else(|| (RuleShape::Block(RuleBlock::default()), Vec::new()));
    TypeDef {
        name,
        path: field("path").unwrap_or_else(|| Name::new("")),
        name_field: field("name_field"),
        skip_root_keys: block
            .and_then(|block| block.field("skip_root_key"))
            .map_or_else(Vec::new, |field| atoms_of(&field.value)),
        type_key_filter: annotations.type_key_filter(),
        starts_with: field("starts_with"),
        path_file: field("path_file"),
        path_extension: field("path_extension"),
        path_strict: field("path_strict").is_some_and(|value| value == "yes"),
        type_per_file: field("type_per_file").is_some_and(|value| value == "yes"),
        unique: annotations.unique(),
        rule,
        subtypes,
        loc,
    }
}

/// Keys of `type[...]` bodies that configure extraction instead of defining fields.
const STRUCTURAL_TYPE_KEYS: &[&str] = &[
    "path",
    "name_field",
    "skip_root_key",
    "starts_with",
    "path_file",
    "path_extension",
    "path_strict",
    "type_per_file",
];

pub(super) fn type_rule_and_subtypes(
    block: &CwtBlock,
    skip: &[&str],
) -> (RuleShape, Vec<TypeSubtype>) {
    let mut fields = Vec::new();
    let mut items = Vec::new();
    let mut subtypes = Vec::new();
    for item in &block.items {
        match item {
            CwtItem::Field(field) => {
                let key = normalize_atom(&field.key);
                if let Some(subtype_name) = subtype_name(key.as_str()) {
                    let mut subtype = TypeSubtype {
                        name: subtype_name,
                        type_key_filter: field.annotations.type_key_filter(),
                        only_if_not: field.annotations.only_if_not(),
                        push_scope: field.annotations.push_scope(),
                        rule: to_rule_shape(&field.value, 0),
                    };
                    if subtype.type_key_filter.is_empty() {
                        subtype.type_key_filter = field
                            .annotations
                            .option_list("type_key_filter")
                            .into_iter()
                            .map(|name| normalize_atom(&name))
                            .collect();
                    }
                    subtypes.push(subtype);
                    continue;
                }
                if skip.iter().any(|skip_key| *skip_key == key.as_str()) {
                    continue;
                }
                fields.push(RuleField {
                    key,
                    rhs: to_rule_shape(&field.value, 0),
                    cardinality: cardinality_of(&field.annotations),
                    severity: Severity::from_token(field.annotations.severity()),
                    scope: FieldScope {
                        push: field.annotations.push_scope(),
                        replace: field.annotations.replace_scope(),
                    },
                });
            }
            CwtItem::Atom(atom) => items.push(RuleShape::Atom(normalize_atom(atom))),
            CwtItem::Block(nested) => items.push(RuleShape::Block(block_shape(nested, 0))),
        }
    }
    (RuleShape::Block(RuleBlock { fields, items }), subtypes)
}

fn subtype_name(key: &str) -> Option<Name> {
    let inner = key.strip_prefix("subtype[")?.strip_suffix(']')?;
    let normalized = normalize_atom(&Name::new(inner));
    (!normalized.is_empty()).then_some(normalized)
}
