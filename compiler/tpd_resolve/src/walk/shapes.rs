//! Argument shape, cardinality and value rules.

use std::collections::HashMap;

use tpd_config::{RuleShape, Schema};
use tpd_hir::{CallKind, HirArena, HirId, HirStatement, HirValue};
use tpd_span::{FileSpan, Name, Span};

use crate::shape;
use crate::types::{ShapeActual, ShapeViolation, ValueIssueKind};

use super::Walker;
use super::rules::{aggregate_cardinality, is_literal_field, numeric_expression};
use super::values::{ValueProblem, ValueWalk, collect_value_problems};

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
        let mut shapes: Vec<&RuleShape> = match statement.call {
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
        // Some block kinds are written both as definitions (`common/ai_strategy`) and as
        // inline blocks inside another definition (`ai_strategy` inside a plan). The call
        // alias models only the older field set there; when the block is shaped like the
        // content type's own rule (a `<type>_rule` wildcard namespace), the definition rule
        // is the authoritative shape for those fields.
        if let Some(fallback) = self.inline_type_rule(lookup) {
            shapes.push(fallback);
        }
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
                    nested_cardinality: true,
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
            // A key can also be a definition-shaped block inside a content type while an
            // unrelated effect shares its name (`add_trait` is a character effect and a
            // military-industrial-organization field). When a type rule declares the key
            // with a block shape, a block that satisfies that rule is not an unknown call
            // argument.
            for shape in definition_field_shapes(self.schema, lookup) {
                let mut candidate: Vec<ValueProblem> = Vec::new();
                collect_value_problems(
                    shape,
                    arena,
                    block,
                    schema,
                    ValueWalk {
                        depth: 0,
                        allow_unknown: true,
                        report_cardinality: false,
                        nested_cardinality: true,
                    },
                    &mut candidate,
                );
                if candidate.is_empty() {
                    return;
                }
            }
            self.push_value_problems(&label, problems, span);
        }
    }

    /// Rule of a content type whose body accepts an inline namespace wildcard.
    ///
    /// `type[ai_strategy]`'s rule declares `alias_name[ai_strategy_rule]`, so an inline
    /// `ai_strategy = { ... }` block inside a plan is a definition-shaped block, not only the
    /// fixed field set of the older `alias[effect:ai_strategy]` call.
    fn inline_type_rule(&self, lookup: &str) -> Option<&RuleShape> {
        let type_def = self.schema.types.get(lookup)?;
        let RuleShape::Block(block) = &type_def.rule else {
            return None;
        };
        let prefix = format!("alias_name[{}", lookup.to_ascii_lowercase());
        let namespaced = block
            .fields
            .iter()
            .any(|field| field.key.as_str().to_ascii_lowercase().starts_with(&prefix));
        namespaced.then_some(&type_def.rule)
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
        // `random`/`random_select_effect` select among *effects*, so their children are
        // effects rather than weights; only `random_list` keys are weighted outcomes.
        if lookup == "random_list" {
            for (_, child) in arena.statements(*block) {
                let key = child.key.as_str();
                if exempt_field(key) || numeric_expression(key) {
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
                if !numeric_expression(atom.as_str()) {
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

/// Child statements grouped by lower-case key.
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

/// Fields that commonly occur in rule blocks without being declared by the schema.
pub(super) fn exempt_field(key: &str) -> bool {
    matches!(key, "limit" | "log" | "seed" | "chance")
}

/// Occurrence counts by lower-case key.
pub(super) fn child_key_counts(arena: &HirArena, block: HirId) -> HashMap<String, usize> {
    let mut counts = HashMap::new();
    for (_, statement) in arena.statements(block) {
        *counts
            .entry(statement.key.as_str().to_ascii_lowercase())
            .or_insert(0) += 1;
    }
    counts
}

/// Cardinality problems for one rule block, aggregated over alternative declarations.
pub(super) fn block_cardinality(
    block_rule: &tpd_config::RuleBlock,
    counts: &HashMap<String, usize>,
) -> Vec<FieldViolation> {
    let mut groups: HashMap<String, Vec<&tpd_config::RuleField>> = HashMap::new();
    for field in &block_rule.fields {
        if !is_literal_field(field) {
            continue;
        }
        groups
            .entry(field.key.as_str().to_ascii_lowercase())
            .or_default()
            .push(field);
    }
    let mut violations = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    for field in &block_rule.fields {
        if !is_literal_field(field) {
            continue;
        }
        let lower = field.key.as_str().to_ascii_lowercase();
        if !seen.insert(lower.clone()) {
            continue;
        }
        let Some(group) = groups.get(&lower) else {
            continue;
        };
        let (min, max) = aggregate_cardinality(group);
        let actual = counts.get(&lower).copied().unwrap_or(0);
        let min_count = usize::try_from(min).unwrap_or(usize::MAX);
        let max_count = max.map(|max| usize::try_from(max).unwrap_or(usize::MAX));
        if actual < min_count || max_count.is_some_and(|max| actual > max) {
            violations.push((Name::new(field.key.as_str()), min, max, actual));
        }
    }
    violations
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
        RuleShape::Block(block) => violations.extend(block_cardinality(block, counts)),
    }
}

/// Block-shaped declarations of `key` anywhere in a content type rule.
///
/// Definitions and effect calls can share a key; these are the candidate rule shapes that
/// treat the block as a definition-shaped record rather than as call arguments.
fn definition_field_shapes<'a>(schema: &'a Schema, key: &str) -> Vec<&'a RuleShape> {
    let mut shapes = Vec::new();
    for type_def in schema.types.values() {
        collect_definition_field(&type_def.rule, key, &mut shapes);
        for subtype in &type_def.subtypes {
            collect_definition_field(&subtype.rule, key, &mut shapes);
        }
    }
    shapes
}

fn collect_definition_field<'a>(shape: &'a RuleShape, key: &str, shapes: &mut Vec<&'a RuleShape>) {
    match shape {
        RuleShape::Atom(_) => {}
        RuleShape::Union(variants) => {
            for variant in variants {
                collect_definition_field(variant, key, shapes);
            }
        }
        RuleShape::Block(block) => {
            for field in &block.fields {
                if field.key.as_str().eq_ignore_ascii_case(key) && shape_has_block(&field.rhs) {
                    shapes.push(&field.rhs);
                }
                collect_definition_field(&field.rhs, key, shapes);
            }
            for item in &block.items {
                collect_definition_field(item, key, shapes);
            }
        }
    }
}

fn shape_has_block(shape: &RuleShape) -> bool {
    match shape {
        RuleShape::Block(_) => true,
        RuleShape::Union(variants) => variants.iter().any(shape_has_block),
        RuleShape::Atom(_) => false,
    }
}
