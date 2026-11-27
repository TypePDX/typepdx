//! Argument shapes: matching, key collection and reference extraction.
//!
//! CWTools argument rules describe which values are valid and where references to content
//! live (`<idea>`, `<focus>`, `enum[country_tags]`, `scope[state]`, ...). These helpers walk
//! a rule shape against a lowered statement and report references through a callback, so the
//! collector does not need to know about rule shapes.
//!
//! The walk reads only HIR data: the cleaned atom, its quoted flag and span, the typed block
//! value and the child statement handles.

use std::collections::HashSet;

use tpd_config::{AtomRule, RuleShape, Schema};
use tpd_hir::{AtomValue, HirArena, HirNode, HirStatement, HirValue};
use tpd_index::ContentDb;
use tpd_span::{Name, Span};

use crate::data::REF_TYPE_FAMILIES;
use crate::types::RefKind;

/// True when a shape accepts an actual value form (`atom` or `block`).
pub(crate) fn shape_accepts(shape: &RuleShape, actual: &str) -> bool {
    match shape {
        RuleShape::Atom(_) => actual == "atom",
        RuleShape::Block(_) => actual == "block",
        RuleShape::Union(shapes) => shapes.iter().any(|shape| shape_accepts(shape, actual)),
    }
}

/// True when the shape references an alias rule that is not expanded yet.
pub(crate) fn shape_has_alias(shape: &RuleShape) -> bool {
    match shape {
        RuleShape::Atom(rule) => rule.as_str().contains("alias"),
        RuleShape::Block(_) => false,
        RuleShape::Union(shapes) => shapes.iter().any(shape_has_alias),
    }
}

/// Argument forms accepted by any of the shapes.
pub(crate) fn expected_kinds(shapes: &[RuleShape]) -> crate::ShapeExpectation {
    let mut atom = false;
    let mut block = false;
    fn visit(shape: &RuleShape, atom: &mut bool, block: &mut bool) {
        match shape {
            RuleShape::Atom(_) => *atom = true,
            RuleShape::Block(_) => *block = true,
            RuleShape::Union(shapes) => {
                for shape in shapes {
                    visit(shape, atom, block);
                }
            }
        }
    }
    for shape in shapes {
        visit(shape, &mut atom, &mut block);
    }
    match (atom, block) {
        (true, true) => crate::ShapeExpectation::AtomOrBlock,
        (true, false) => crate::ShapeExpectation::Atom,
        (false, true) => crate::ShapeExpectation::Block,
        (false, false) => crate::ShapeExpectation::Unknown,
    }
}

/// Collects the block keys a shape allows.
pub(crate) fn collect_shape_keys(shape: &RuleShape, keys: &mut HashSet<Name>) {
    match shape {
        RuleShape::Atom(_) => {}
        RuleShape::Union(variants) => {
            for variant in variants {
                collect_shape_keys(variant, keys);
            }
        }
        RuleShape::Block(block) => collect_block_keys(block, keys),
    }
}

fn collect_block_keys(block: &tpd_config::RuleBlock, keys: &mut HashSet<Name>) {
    for field in &block.fields {
        keys.insert(field.key.clone());
    }
    for item in &block.items {
        if let RuleShape::Block(nested) = item {
            collect_block_keys(nested, keys);
        }
    }
}

/// Walks a rule shape against a statement and reports every reference found.
pub(crate) fn collect_shape_references(
    index: &ContentDb,
    schema: &Schema,
    shape: &RuleShape,
    arena: &HirArena,
    statement: &HirStatement,
    sink: &mut dyn FnMut(RefKind, Name, Span),
) {
    walk_value(index, schema, shape, arena, &statement.value, sink);
}

fn walk_value(
    index: &ContentDb,
    schema: &Schema,
    shape: &RuleShape,
    arena: &HirArena,
    value: &HirValue,
    sink: &mut dyn FnMut(RefKind, Name, Span),
) {
    match shape {
        RuleShape::Union(variants) => {
            for variant in variants {
                walk_value(index, schema, variant, arena, value, sink);
            }
        }
        RuleShape::Atom(rule) => {
            if let HirValue::Atom(atom) = value
                && let Some((kind, target)) =
                    ref_from_rule(index, schema, rule, atom.name(), atom.is_quoted())
            {
                sink(kind, target, atom.span());
            }
        }
        RuleShape::Block(block) => match value {
            HirValue::Block(block_id) => {
                for &element in arena.items(*block_id) {
                    match arena.node(element) {
                        Some(HirNode::Statement(child)) => {
                            let matching: Vec<&tpd_config::RuleField> = block
                                .fields
                                .iter()
                                .filter(|field| field.key.as_str() == child.key.as_str())
                                .collect();
                            if matching.len() > 1
                                && literal_alternative_accepts(
                                    index,
                                    schema,
                                    &matching,
                                    &child.value,
                                )
                            {
                                // Several declarations accept the key and one of them is a
                                // literal value: the atom is the literal, not a reference.
                                // (For example `phase = no` beside `phase = enum[phases]`.)
                                continue;
                            }
                            for field in matching {
                                walk_value(index, schema, &field.rhs, arena, &child.value, sink);
                            }
                        }
                        Some(HirNode::Atom(atom)) => {
                            for item in &block.items {
                                walk_atom(index, schema, item, atom, sink);
                            }
                        }
                        Some(HirNode::Block(_)) | None => {}
                    }
                }
            }
            HirValue::Atom(atom) => {
                if let Some(item) = block.items.first() {
                    walk_atom(index, schema, item, atom, sink);
                }
            }
            HirValue::None => {}
        },
    }
}

fn walk_atom(
    index: &ContentDb,
    schema: &Schema,
    shape: &RuleShape,
    atom: &AtomValue,
    sink: &mut dyn FnMut(RefKind, Name, Span),
) {
    match shape {
        RuleShape::Union(variants) => {
            for variant in variants {
                walk_atom(index, schema, variant, atom, sink);
            }
        }
        RuleShape::Atom(rule) => {
            if let Some((kind, target)) =
                ref_from_rule(index, schema, rule, atom.name(), atom.is_quoted())
            {
                sink(kind, target, atom.span());
            }
        }
        RuleShape::Block(block) => {
            if let Some(item) = block.items.first() {
                walk_atom(index, schema, item, atom, sink);
            }
        }
    }
}

/// True when one of the matching declarations accepts the atom as a literal keyword instead
/// of a reference.
///
/// CWTools configs commonly list a literal alternative beside a typed one for the same key
/// (`phase = enum[phases]` and `phase = no`); such literals must not be reported as enum
/// values.
fn literal_alternative_accepts(
    index: &ContentDb,
    schema: &Schema,
    fields: &[&tpd_config::RuleField],
    value: &HirValue,
) -> bool {
    let HirValue::Atom(atom) = value else {
        return false;
    };
    fields
        .iter()
        .any(|field| shape_literal_accepts(index, schema, &field.rhs, atom))
}

fn shape_literal_accepts(
    index: &ContentDb,
    schema: &Schema,
    shape: &RuleShape,
    atom: &AtomValue,
) -> bool {
    match shape {
        RuleShape::Union(variants) => variants
            .iter()
            .any(|variant| shape_literal_accepts(index, schema, variant, atom)),
        RuleShape::Atom(rule) => {
            rule.as_str().eq_ignore_ascii_case(atom.name().as_str())
                && ref_from_rule(index, schema, rule, atom.name(), atom.is_quoted()).is_none()
        }
        RuleShape::Block(_) => false,
    }
}

fn ref_from_rule(
    index: &ContentDb,
    schema: &Schema,
    rule: &Name,
    atom: &Name,
    quoted: bool,
) -> Option<(RefKind, Name)> {
    let value = atom.as_str().trim();
    if value.is_empty() {
        return None;
    }
    // The walked rule comes from the schema's own effect/trigger shapes, so the index has
    // always classified it; scalar and opaque rules are not references.
    match schema.index().atom(rule)? {
        AtomRule::ContentType(family) => content_type_reference(index, family.as_str(), atom),
        AtomRule::Scope(scope) => scope_reference(index, scope.as_str(), atom),
        AtomRule::Enum(enum_name) => {
            // A literal alternative declared for the same key (`phase = no` beside
            // `phase = enum[phases]`) is a keyword, not an enum member.
            let literal = schema
                .enum_literals
                .get(enum_name.as_str())
                .is_some_and(|literals| literals.contains(atom));
            (!literal
                && (schema.enums.contains_key(enum_name.as_str())
                    || schema.complex_enums.contains_key(enum_name.as_str())))
            .then(|| (RefKind::Enum(enum_name.clone()), atom.clone()))
        }
        AtomRule::LocalisationKey => {
            // `localisation_inline` treats a quoted atom as display text; the
            // `<localisation>` content rule has no such suppression.
            let inline = is_localisation_inline(rule.as_str());
            (!(inline && quoted) && index.symbols.contains_key("localisation"))
                .then(|| (RefKind::Localisation, atom.clone()))
        }
        AtomRule::Sprite => index
            .symbols
            .contains_key("gfx")
            .then(|| (RefKind::Gfx, atom.clone())),
        AtomRule::VariableField => (value.starts_with("var:") || value.starts_with("temp_var:"))
            .then(|| (RefKind::Variable, atom.clone())),
        AtomRule::Int
        | AtomRule::Float { .. }
        | AtomRule::Bool
        | AtomRule::Date
        | AtomRule::ValueSet(_)
        | AtomRule::Opaque(_) => None,
    }
}

/// Reference implied by a `<type>` content rule.
fn content_type_reference(index: &ContentDb, family: &str, atom: &Name) -> Option<(RefKind, Name)> {
    // `AtomRule::parse` canonicalises `<country_tag>` to `country_tag_file`; that family is
    // resolved through its own extraction instead of the content-type gate.
    if family == "country_tag_file" {
        return index
            .symbols
            .contains_key("country_tag_file")
            .then(|| (RefKind::Type(Name::new("country_tag_file")), atom.clone()));
    }
    (REF_TYPE_FAMILIES.contains(&family) && index.symbols.contains_key(family))
        .then(|| (RefKind::Type(Name::new(family)), atom.clone()))
}

/// Reference implied by a `scope[...]` rule.
fn scope_reference(index: &ContentDb, scope: &str, atom: &Name) -> Option<(RefKind, Name)> {
    let value = atom.as_str().trim();
    match scope {
        "state" => value
            .chars()
            .all(|character| character.is_ascii_digit())
            .then(|| (RefKind::StateId, atom.clone())),
        "country" => {
            if value.chars().all(|character| character.is_ascii_digit()) || !looks_like_tag(value) {
                None
            } else {
                index
                    .symbols
                    .contains_key("country_tag_file")
                    .then(|| (RefKind::Type(Name::new("country_tag_file")), atom.clone()))
            }
        }
        "character" => index
            .symbols
            .contains_key("character")
            .then(|| (RefKind::Type(Name::new("character")), atom.clone())),
        _ => None,
    }
}

/// True for the `localisation_inline` rule; only it suppresses quoted atoms.
fn is_localisation_inline(rule: &str) -> bool {
    rule.split_once('[').map_or(rule, |(base, _)| base).trim() == "localisation_inline"
}

fn looks_like_tag(atom: &str) -> bool {
    atom.len() == 3 && atom.chars().all(|character| character.is_ascii_uppercase())
}
