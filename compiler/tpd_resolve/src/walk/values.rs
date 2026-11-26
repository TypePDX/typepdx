//! Rule evaluation for argument blocks and definition bodies.
//!
//! A CWTools rule may declare one key several times (alternatives) and may use key patterns
//! (`scalar`, `int`, `<type>`, `alias_name[...]`). The walk therefore keeps all declarations
//! of a key as alternatives. Atom values are accepted when any declaration accepts them;
//! block values are validated against the union of every matching block declaration, which
//! mirrors how CWTools fragments contribute fields to one body (character roles, event
//! kinds, ...). Several rule shapes can be evaluated together, which is how definition
//! bodies see their type rule plus every subtype fragment without copying rule blocks per
//! definition.

use tpd_config::{RuleBlock, RuleShape, Schema};
use tpd_hir::{AtomValue, HirArena, HirId, HirValue};
use tpd_span::Name;

use super::rules::{block_accepts_key, fields_for_key};
use super::shapes::{child_key_counts, child_statements, exempt_field};

/// CWTools `values` entries that describe expression types rather than enumerations: their
/// atoms are variable names, array expressions and similar run-time references, so membership
/// cannot be checked statically.
const OPEN_VALUE_SETS: &[&str] = &["variable", "array", "arrays_compatible_with_operators"];

/// One problem found while evaluating a rule against a block.
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub(super) enum ValueProblem {
    /// Field occurrence count outside the rule cardinality.
    Card {
        field: Name,
        min: u32,
        max: Option<u32>,
        actual: usize,
    },
    /// Field not declared by any rule shape.
    Unknown { field: Name },
    /// Atom value has the wrong type, range or value-set membership.
    Value {
        field: Name,
        expected: String,
        actual: String,
    },
}

/// How one value-rule walk reports nested problems.
#[derive(Clone, Copy)]
pub(super) struct ValueWalk {
    /// Nesting depth of the rule block.
    pub(super) depth: usize,
    /// Report fields the rule does not declare.
    pub(super) allow_unknown: bool,
    /// Report field cardinality problems at this level.
    pub(super) report_cardinality: bool,
    /// Report field cardinality problems in nested blocks (call arguments keep them,
    /// definition bodies relax subtype requirements and must not).
    pub(super) nested_cardinality: bool,
}

impl ValueWalk {
    fn nested(self) -> Self {
        Self {
            depth: self.depth.saturating_add(1),
            allow_unknown: true,
            report_cardinality: self.nested_cardinality,
            nested_cardinality: self.nested_cardinality,
        }
    }
}

/// Evaluates one rule shape against a block.
pub(super) fn collect_value_problems(
    shape: &RuleShape,
    arena: &HirArena,
    block: HirId,
    schema: &Schema,
    walk: ValueWalk,
    problems: &mut Vec<ValueProblem>,
) {
    collect_value_problems_for(&[shape], arena, block, schema, walk, problems);
}

/// Evaluates several rule shapes as one alternative set against a block.
pub(super) fn collect_value_problems_for(
    shapes: &[&RuleShape],
    arena: &HirArena,
    block: HirId,
    schema: &Schema,
    walk: ValueWalk,
    problems: &mut Vec<ValueProblem>,
) {
    if walk.depth > 4 {
        return;
    }
    let mut blocks: Vec<&RuleBlock> = Vec::new();
    for shape in shapes {
        collect_block_rules(shape, &mut blocks);
    }
    if blocks.is_empty() {
        return;
    }
    collect_block_value_problems(&blocks, arena, block, schema, walk, problems);
}

fn collect_block_rules<'a>(shape: &'a RuleShape, out: &mut Vec<&'a RuleBlock>) {
    match shape {
        RuleShape::Block(block) => out.push(block),
        RuleShape::Union(variants) => {
            for variant in variants {
                collect_block_rules(variant, out);
            }
        }
        RuleShape::Atom(_) => {}
    }
}

fn collect_block_value_problems(
    blocks: &[&RuleBlock],
    arena: &HirArena,
    block: HirId,
    schema: &Schema,
    walk: ValueWalk,
    problems: &mut Vec<ValueProblem>,
) {
    let counts = child_statements(arena, block);
    if walk.report_cardinality {
        let key_counts = child_key_counts(arena, block);
        for (field, min, max, actual) in block_cardinality(blocks, &key_counts) {
            problems.push(ValueProblem::Card {
                field,
                min,
                max,
                actual,
            });
        }
    }
    for (key, children) in &counts {
        let candidates = fields_for_key_across(blocks, key);
        if candidates.is_empty() {
            continue;
        }
        let mut atom_rules: Vec<&Name> = Vec::new();
        let mut block_rules: Vec<&RuleBlock> = Vec::new();
        for field in &candidates {
            collect_components(&field.rhs, &mut atom_rules, &mut block_rules);
        }
        // An empty block declaration is CWTools' way of saying "this slot exists but its
        // content is defined elsewhere" (character `instance.advisor`); it accepts content.
        let has_block_rule = block_rules
            .iter()
            .any(|rule| !rule.fields.is_empty() || !rule.items.is_empty());
        for &child_id in children {
            let Some(child) = arena.statement(child_id) else {
                continue;
            };
            match &child.value {
                HirValue::Atom(atom) => {
                    if atom_rules.is_empty() {
                        continue;
                    }
                    if atom_rules
                        .iter()
                        .any(|rule| atom_type_problem(schema, rule, atom).is_none())
                    {
                        continue;
                    }
                    if let Some((expected, actual)) = atom_rules
                        .iter()
                        .find_map(|rule| atom_type_problem(schema, rule, atom))
                    {
                        problems.push(ValueProblem::Value {
                            field: Name::new(child.key.as_str()),
                            expected,
                            actual,
                        });
                    }
                }
                HirValue::Block(child_block) => {
                    if !has_block_rule {
                        continue;
                    }
                    collect_block_value_problems(
                        &block_rules,
                        arena,
                        *child_block,
                        schema,
                        walk.nested(),
                        problems,
                    );
                }
                HirValue::None => {}
            }
        }
    }
    if walk.allow_unknown {
        for key in counts.keys() {
            if blocks
                .iter()
                .any(|rule_block| block_accepts_key(rule_block, key))
                || exempt_field(key)
            {
                continue;
            }
            problems.push(ValueProblem::Unknown {
                field: Name::new(key),
            });
        }
    }
}

/// Cardinality of one value block when several alternative declarations apply.
///
/// A field required by only some alternatives (CWTools repeats `focus = { ... }` for
/// different focus shapes) is optional in the merged view, so nested requiredness is only
/// enforced for fields every alternative declares.
pub(super) fn block_cardinality(
    blocks: &[&RuleBlock],
    counts: &std::collections::HashMap<String, usize>,
) -> Vec<crate::walk::shapes::FieldViolation> {
    let mut order: Vec<String> = Vec::new();
    let mut per_block: Vec<std::collections::HashMap<String, Vec<&tpd_config::RuleField>>> =
        Vec::new();
    for block in blocks {
        let mut grouped: std::collections::HashMap<String, Vec<&tpd_config::RuleField>> =
            std::collections::HashMap::new();
        for field in &block.fields {
            if !super::rules::is_literal_field(field) {
                continue;
            }
            let lower = field.key.as_str().to_ascii_lowercase();
            if !order.contains(&lower) {
                order.push(lower.clone());
            }
            grouped.entry(lower).or_default().push(field);
        }
        per_block.push(grouped);
    }
    let mut violations = Vec::new();
    for key in order {
        let mut min: u32 = u32::MAX;
        let mut max: Option<u32> = Some(u32::MAX);
        let mut name = None;
        let mut declared_everywhere = true;
        for grouped in &per_block {
            let Some(declarations) = grouped.get(&key) else {
                declared_everywhere = false;
                max = None;
                continue;
            };
            name = name.or_else(|| declarations.first().map(|field| field.key.clone()));
            let (block_min, block_max) = super::rules::aggregate_cardinality(declarations);
            min = min.min(block_min);
            max = match (max, block_max) {
                (Some(current), Some(value)) => Some(current.min(value)),
                _ => None,
            };
        }
        if !declared_everywhere {
            min = 0;
            max = None;
        }
        if min == u32::MAX {
            min = 0;
        }
        let Some(name) = name else {
            continue;
        };
        let actual = counts.get(&key).copied().unwrap_or(0);
        let min_count = usize::try_from(min).unwrap_or(usize::MAX);
        let max_count = max.map(|value| usize::try_from(value).unwrap_or(usize::MAX));
        if actual < min_count || max_count.is_some_and(|value| actual > value) {
            violations.push((name, min, max, actual));
        }
    }
    violations
}

fn fields_for_key_across<'a>(
    blocks: &[&'a RuleBlock],
    key: &str,
) -> Vec<&'a tpd_config::RuleField> {
    blocks
        .iter()
        .flat_map(|rule_block| fields_for_key(rule_block, key))
        .collect()
}

fn collect_components<'a>(
    shape: &'a RuleShape,
    atoms: &mut Vec<&'a Name>,
    blocks: &mut Vec<&'a RuleBlock>,
) {
    match shape {
        RuleShape::Atom(rule) => atoms.push(rule),
        RuleShape::Block(block) => blocks.push(block),
        RuleShape::Union(variants) => {
            for variant in variants {
                collect_components(variant, atoms, blocks);
            }
        }
    }
}

/// True for atoms the engine resolves at run time (`@constant`, `var:`, `event_target:`,
/// scope chains such as `TAG.variable`, array indices, `$param$`); their values cannot be
/// validated against a static type or value set.
fn is_dynamic_value(value: &str) -> bool {
    if value.parse::<f64>().is_ok() {
        return false;
    }
    value.contains('@')
        || value.contains(':')
        || value.contains('^')
        || value.contains('$')
        || value.contains('.')
        || value.contains('[')
        || value.contains(']')
}

fn atom_type_problem(schema: &Schema, rule: &Name, atom: &AtomValue) -> Option<(String, String)> {
    let raw = rule.as_str().trim();
    let (base, args) = raw.split_once('[').map_or((raw, None), |(base, rest)| {
        (base.trim(), rest.strip_suffix(']').map(str::trim))
    });
    let value = atom.as_str();
    match base {
        "int" | "integer" => {
            if is_dynamic_value(value) {
                return None;
            }
            // The engine accepts fractional numeric literals for integer fields and
            // truncates them (vanilla content relies on this); only non-numbers are wrong.
            value
                .parse::<f64>()
                .err()
                .map(|_| ("int".to_owned(), value.to_owned()))
        }
        "float" | "number" => {
            if is_dynamic_value(value) {
                return None;
            }
            let parsed = value.parse::<f64>().ok()?;
            if let Some(range) = args
                && let Some((min, max)) = range.split_once("..")
                && let (Ok(min), Ok(max)) = (min.trim().parse::<f64>(), max.trim().parse::<f64>())
                && (parsed < min || parsed > max)
            {
                return Some((format!("float in {}..{}", min, max), value.to_owned()));
            }
            None
        }
        "percentage_field" | "percentage" => {
            if is_dynamic_value(value) {
                return None;
            }
            value
                .parse::<f64>()
                .err()
                .map(|_| ("percentage".to_owned(), value.to_owned()))
        }
        "bool" => {
            if is_dynamic_value(value) {
                return None;
            }
            (!matches!(value, "yes" | "no")).then(|| ("yes/no".to_owned(), value.to_owned()))
        }
        "date_field" | "date" => {
            let valid = !value.is_empty()
                && value
                    .chars()
                    .all(|character| character.is_ascii_digit() || matches!(character, '.' | '-'));
            (!valid).then(|| ("date".to_owned(), value.to_owned()))
        }
        "value_set" | "value" => {
            let set = args?;
            if OPEN_VALUE_SETS.contains(&set) || is_dynamic_value(value) {
                return None;
            }
            let values = schema.values.get(set)?;
            (!values.iter().any(|candidate| candidate == atom.name()))
                .then(|| (format!("value of value_set `{set}`"), value.to_owned()))
        }
        _ => None,
    }
}
