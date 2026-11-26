//! Argument shape, cardinality and value rules.

use std::collections::{HashMap, HashSet};

use tpd_config::{RuleShape, Schema};
use tpd_hir::{AtomValue, CallKind, HirArena, HirId, HirStatement, HirValue};
use tpd_span::{FileSpan, Name, Span};

use crate::shape;
use crate::types::{ShapeActual, ShapeViolation, ValueIssueKind};

use super::Walker;

/// One cardinality violation in a block: field, minimum, maximum and observed count.
pub(super) type FieldViolation = (Name, u32, Option<u32>, usize);

impl Walker<'_> {
    pub(super) fn check_shape(&mut self, statement: &HirStatement, lookup: &str, span: Span) {
        let shapes: Vec<RuleShape> = match statement.call {
            CallKind::Effect => self
                .schema
                .effects
                .get(lookup)
                .into_iter()
                .flatten()
                .map(|overload| overload.rhs.clone())
                .collect(),
            CallKind::Trigger => self
                .schema
                .triggers
                .get(lookup)
                .into_iter()
                .flatten()
                .map(|overload| overload.rhs.clone())
                .collect(),
            _ => return,
        };
        if shapes.is_empty() || shapes.iter().any(shape::shape_has_alias) {
            return;
        }
        let actual = match &statement.value {
            HirValue::Atom(_) => ShapeActual::Atom,
            HirValue::Block(_) => ShapeActual::Block,
            HirValue::None => ShapeActual::Missing,
        };
        if shapes
            .iter()
            .any(|shape| shape::shape_accepts(shape, actual.as_str()))
        {
            return;
        }
        self.collector
            .resolved
            .shape_violations
            .push(ShapeViolation {
                name: statement.key.clone(),
                expected: shape::expected_kinds(&shapes),
                actual,
                site: FileSpan::new(self.file, span),
                count: 1,
            });
    }

    /// Checks field cardinalities of a call's argument block against schema rules.
    pub(super) fn check_call_cardinality(&mut self, statement: &HirStatement, span: Span) {
        let HirValue::Block(block) = &statement.value else {
            return;
        };
        let lookup = statement
            .schema_key
            .as_deref()
            .unwrap_or(statement.key.as_str());
        let shapes: Vec<&RuleShape> = match statement.call {
            CallKind::Effect => self
                .schema
                .effect(lookup)
                .map(|overloads| overloads.iter().map(|overload| &overload.rhs).collect())
                .unwrap_or_default(),
            CallKind::Trigger => self
                .schema
                .trigger(lookup)
                .map(|overloads| overloads.iter().map(|overload| &overload.rhs).collect())
                .unwrap_or_default(),
            _ => return,
        };
        if shapes.is_empty() {
            return;
        }
        let label = Name::new(lookup);
        let counts = child_key_counts(self.hir.arena(), *block);
        let mut chosen: Option<Vec<FieldViolation>> = None;
        for shape in shapes {
            let mut violations = Vec::new();
            collect_cardinality(shape, &counts, &mut violations);
            if violations.is_empty() {
                chosen = None;
                break;
            }
            if chosen.is_none() {
                chosen = Some(violations);
            }
        }
        if let Some(violations) = chosen {
            for (field, min, max, actual) in violations {
                self.collector.push_cardinality(
                    &label,
                    &field,
                    min,
                    max,
                    actual,
                    FileSpan::new(self.file, span),
                );
            }
        }
    }

    /// Validates unknown fields, atom value types/ranges/value sets and nested rule blocks.
    pub(super) fn check_value_rules(&mut self, statement: &HirStatement, span: Span) {
        let HirValue::Block(block) = &statement.value else {
            return;
        };
        let start = statement.span.start();
        let definition = self
            .collector
            .definition_types
            .get(&(self.file, start))
            .cloned();
        if let Some((type_name, name)) = definition {
            self.check_definition_value_rules(statement, &type_name, &name, *block, span);
            return;
        }
        self.check_call_value_rules(statement, *block, span);
    }

    fn check_call_value_rules(&mut self, statement: &HirStatement, block: HirId, span: Span) {
        let lookup = statement
            .schema_key
            .as_deref()
            .unwrap_or(statement.key.as_str());
        let shapes: Vec<&RuleShape> = match statement.call {
            CallKind::Effect => self
                .schema
                .effect(lookup)
                .map(|overloads| overloads.iter().map(|overload| &overload.rhs).collect())
                .unwrap_or_default(),
            CallKind::Trigger => self
                .schema
                .trigger(lookup)
                .map(|overloads| overloads.iter().map(|overload| &overload.rhs).collect())
                .unwrap_or_default(),
            _ => return,
        };
        if shapes.is_empty() {
            return;
        }
        let label = Name::new(lookup);
        let arena = self.hir.arena();
        let schema = self.schema;
        let mut chosen: Option<Vec<ValueProblem>> = None;
        for shape in shapes {
            let mut problems: Vec<ValueProblem> = Vec::new();
            collect_value_problems(
                shape,
                arena,
                block,
                schema,
                ValueWalk {
                    depth: 0,
                    allow_unknown: true,
                    report_cardinality: false,
                },
                &mut problems,
            );
            if problems.is_empty() {
                chosen = None;
                break;
            }
            if chosen.is_none() {
                chosen = Some(problems);
            }
        }
        if let Some(problems) = chosen {
            self.push_value_problems(&label, problems, span);
        }
    }

    pub(super) fn push_value_problems(
        &mut self,
        label: &Name,
        problems: Vec<ValueProblem>,
        span: Span,
    ) {
        for problem in problems {
            match problem {
                ValueProblem::Card {
                    field,
                    min,
                    max,
                    actual,
                } => self.collector.push_cardinality(
                    label,
                    &field,
                    min,
                    max,
                    actual,
                    FileSpan::new(self.file, span),
                ),
                ValueProblem::Unknown { field } => {
                    self.collector.push_value_issue(
                        ValueIssueKind::UnknownField,
                        label,
                        &field,
                        "declared field",
                        "unknown",
                        FileSpan::new(self.file, span),
                    );
                }
                ValueProblem::Value {
                    field,
                    expected,
                    actual,
                } => {
                    self.collector.push_value_issue(
                        ValueIssueKind::ValueType,
                        label,
                        &field,
                        &expected,
                        &actual,
                        FileSpan::new(self.file, span),
                    );
                }
            }
        }
    }

    /// Validates random weights and AI chance/factor numbers.
    pub(super) fn check_weights(&mut self, statement: &HirStatement, span: Span) {
        let lookup = statement
            .schema_key
            .as_deref()
            .unwrap_or(statement.key.as_str());
        let HirValue::Block(block) = &statement.value else {
            return;
        };
        let arena = self.hir.arena();
        if matches!(lookup, "random_list" | "random" | "random_select_effect") {
            for (_, child) in arena.statements(*block) {
                let key = child.key.as_str();
                if exempt_field(key) || key.parse::<f64>().is_ok() {
                    continue;
                }
                self.collector.push_value_issue(
                    ValueIssueKind::Weight,
                    &Name::new(lookup),
                    &Name::new(key),
                    "numeric weight",
                    key,
                    FileSpan::new(self.file, span),
                );
            }
        }
        if matches!(lookup, "ai_will_do" | "ai_chance") {
            for (_, child) in arena.statements(*block) {
                if child.key != "factor" {
                    continue;
                }
                let HirValue::Atom(atom) = &child.value else {
                    continue;
                };
                if atom.as_str().parse::<f64>().is_err() {
                    self.collector.push_value_issue(
                        ValueIssueKind::Weight,
                        &Name::new(lookup),
                        &Name::new("factor"),
                        "number",
                        atom.as_str(),
                        FileSpan::new(self.file, span),
                    );
                }
            }
        }
    }
}

#[derive(Debug)]
pub(super) enum ValueProblem {
    Card {
        field: Name,
        min: u32,
        max: Option<u32>,
        actual: usize,
    },
    Unknown {
        field: Name,
    },
    Value {
        field: Name,
        expected: String,
        actual: String,
    },
}

pub(super) fn child_statements(arena: &HirArena, block: HirId) -> HashMap<String, Vec<HirId>> {
    let mut counts: HashMap<String, Vec<HirId>> = HashMap::new();
    for (id, statement) in arena.statements(block) {
        counts
            .entry(statement.key.as_str().to_ascii_lowercase())
            .or_default()
            .push(id);
    }
    counts
}

fn shape_block(shape: &RuleShape) -> Option<&tpd_config::RuleBlock> {
    match shape {
        RuleShape::Block(block) => Some(block),
        RuleShape::Union(variants) => variants.iter().find_map(shape_block),
        RuleShape::Atom(_) => None,
    }
}

fn dynamic_field(key: &str) -> bool {
    key.starts_with('<') || key.contains('[') || key.contains(' ') || key == "..."
}

pub(super) fn exempt_field(key: &str) -> bool {
    matches!(key, "limit" | "log" | "seed" | "chance")
}

pub(super) fn collect_declared(
    shape: &RuleShape,
    declared: &mut HashSet<String>,
    wildcard: &mut bool,
) {
    if let Some(block) = shape_block(shape) {
        for field in &block.fields {
            if dynamic_field(field.key.as_str()) {
                *wildcard = true;
            } else {
                declared.insert(field.key.as_str().to_ascii_lowercase());
            }
        }
    }
}

/// How one value-rule walk reports nested problems.
#[derive(Clone, Copy)]
pub(super) struct ValueWalk {
    /// Nesting depth of the rule block.
    pub(super) depth: usize,
    /// Report fields the rule does not declare.
    pub(super) allow_unknown: bool,
    /// Report field cardinality problems.
    pub(super) report_cardinality: bool,
}

pub(super) fn collect_value_problems(
    shape: &RuleShape,
    arena: &HirArena,
    block: HirId,
    schema: &Schema,
    walk: ValueWalk,
    problems: &mut Vec<ValueProblem>,
) {
    if walk.depth > 4 {
        return;
    }
    let Some(rule_block) = shape_block(shape) else {
        return;
    };
    let counts = child_statements(arena, block);
    let mut matched: HashSet<String> = HashSet::new();
    let mut wildcard = false;
    for field in &rule_block.fields {
        let key = field.key.as_str();
        if dynamic_field(key) {
            wildcard = true;
            continue;
        }
        let lower = key.to_ascii_lowercase();
        matched.insert(lower.clone());
        let children = counts.get(&lower).map(Vec::as_slice).unwrap_or(&[]);
        let actual = children.len();
        if walk.report_cardinality {
            let min = usize::try_from(field.cardinality.min).unwrap_or(usize::MAX);
            let max = field
                .cardinality
                .max
                .map(|max| usize::try_from(max).unwrap_or(usize::MAX));
            if actual < min || max.is_some_and(|max| actual > max) {
                problems.push(ValueProblem::Card {
                    field: Name::new(key),
                    min: field.cardinality.min,
                    max: field.cardinality.max,
                    actual,
                });
            }
        }
        for &child_id in children {
            let Some(child) = arena.statement(child_id) else {
                continue;
            };
            match &child.value {
                HirValue::Atom(atom) => {
                    if let RuleShape::Atom(rule) = &field.rhs
                        && let Some((expected, actual)) = atom_type_problem(schema, rule, atom)
                    {
                        problems.push(ValueProblem::Value {
                            field: Name::new(key),
                            expected,
                            actual,
                        });
                    }
                }
                HirValue::Block(child_block) => {
                    if let Some(nested) = shape_block(&field.rhs) {
                        collect_value_problems(
                            &RuleShape::Block(nested.clone()),
                            arena,
                            *child_block,
                            schema,
                            ValueWalk {
                                depth: walk.depth.saturating_add(1),
                                allow_unknown: true,
                                report_cardinality: true,
                            },
                            problems,
                        );
                    }
                }
                HirValue::None => {}
            }
        }
    }
    if walk.allow_unknown && !wildcard {
        for key in counts.keys() {
            if !matched.contains(key) && !exempt_field(key) {
                problems.push(ValueProblem::Unknown {
                    field: Name::new(key),
                });
            }
        }
    }
}

fn atom_type_problem(schema: &Schema, rule: &Name, atom: &AtomValue) -> Option<(String, String)> {
    let raw = rule.as_str().trim();
    let (base, args) = raw.split_once('[').map_or((raw, None), |(base, rest)| {
        (base.trim(), rest.strip_suffix(']').map(str::trim))
    });
    let value = atom.as_str();
    match base {
        "int" | "integer" => value
            .parse::<i64>()
            .err()
            .map(|_| ("int".to_owned(), value.to_owned())),
        "float" | "number" => {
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
        "percentage_field" | "percentage" => value
            .parse::<f64>()
            .err()
            .map(|_| ("percentage".to_owned(), value.to_owned())),
        "bool" => (!matches!(value, "yes" | "no")).then(|| ("yes/no".to_owned(), value.to_owned())),
        "date_field" | "date" => {
            let valid = !value.is_empty()
                && value
                    .chars()
                    .all(|character| character.is_ascii_digit() || matches!(character, '.' | '-'));
            (!valid).then(|| ("date".to_owned(), value.to_owned()))
        }
        "value_set" | "value" => {
            let set = args?;
            let values = schema.values.get(set)?;
            (!values.iter().any(|candidate| candidate == atom.name()))
                .then(|| (format!("value of value_set `{set}`"), value.to_owned()))
        }
        _ => None,
    }
}

pub(super) fn child_key_counts(arena: &HirArena, block: HirId) -> HashMap<String, usize> {
    let mut counts = HashMap::new();
    for (_, statement) in arena.statements(block) {
        *counts
            .entry(statement.key.as_str().to_ascii_lowercase())
            .or_insert(0) += 1;
    }
    counts
}

pub(super) fn collect_cardinality(
    shape: &RuleShape,
    counts: &HashMap<String, usize>,
    violations: &mut Vec<FieldViolation>,
) {
    match shape {
        RuleShape::Atom(_) => {}
        RuleShape::Union(variants) => {
            for variant in variants {
                collect_cardinality(variant, counts, violations);
            }
        }
        RuleShape::Block(block) => {
            for field in &block.fields {
                let key = field.key.as_str();
                if key.starts_with('<') || key.contains('[') || key.contains(' ') || key == "..." {
                    continue;
                }
                let count = counts.get(&key.to_ascii_lowercase()).copied().unwrap_or(0);
                let min = usize::try_from(field.cardinality.min).unwrap_or(usize::MAX);
                let max = field
                    .cardinality
                    .max
                    .map(|max| usize::try_from(max).unwrap_or(usize::MAX));
                if count < min {
                    violations.push((
                        Name::new(key),
                        field.cardinality.min,
                        field.cardinality.max,
                        count,
                    ));
                } else if let Some(max) = max
                    && count > max
                {
                    violations.push((
                        Name::new(key),
                        field.cardinality.min,
                        field.cardinality.max,
                        count,
                    ));
                }
            }
        }
    }
}
