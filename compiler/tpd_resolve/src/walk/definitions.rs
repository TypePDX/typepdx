//! Definition-level rules driven by the definition-type map: field cardinality and value
//! rules of content definitions.

use tpd_config::RuleShape;
use tpd_hir::{HirId, HirStatement, HirValue};
use tpd_span::{FileSpan, Name, Span};

use super::Walker;
use super::rules::{relax_min_shape, shape_accepts_key};
use super::shapes::{child_key_counts, child_statements, collect_cardinality, exempt_field};
use super::values::{ValueProblem, ValueWalk, collect_value_problems_for};

impl Walker<'_> {
    /// Checks field cardinalities of a content definition against its type rule.
    pub(super) fn check_definition_cardinality(&mut self, statement: &HirStatement, span: Span) {
        let start = statement.span.start();
        let Some((type_name, name)) = self
            .collector
            .definition_types
            .get(&(self.file, start))
            .cloned()
        else {
            return;
        };
        let Some(type_def) = self.schema.types.get(&type_name) else {
            return;
        };
        let HirValue::Block(block) = &statement.value else {
            return;
        };
        // A type with no declared fields has no field-level contract (CWTools declares the
        // path only, for example `script_constant`); reporting every field as unknown would
        // be noise.
        if !type_declares_fields(type_def) {
            return;
        }
        let label = Name::new(format!("{type_name} `{name}`"));
        let counts = child_key_counts(self.hir.arena(), *block);
        let mut violations = Vec::new();
        collect_cardinality(&type_def.rule, &counts, &mut violations);
        for subtype in &type_def.subtypes {
            if subtype
                .type_key_filter
                .iter()
                .any(|filter| filter.as_str() == statement.key.as_str())
            {
                let relaxed = relax_min_shape(&subtype.rule);
                collect_cardinality(&relaxed, &counts, &mut violations);
            }
        }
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

    /// Validates the fields of a content definition against its type rule and subtypes.
    ///
    /// Subtypes carry alternative role blocks (character advisors, event kinds, ...), so all
    /// of them contribute accepted fields regardless of the definition key: a character body
    /// may mix a `country_leader` block with an `advisor` block.
    pub(super) fn check_definition_value_rules(
        &mut self,
        _statement: &HirStatement,
        type_name: &Name,
        name: &Name,
        block: HirId,
        span: Span,
    ) {
        let Some(type_def) = self.schema.types.get(type_name) else {
            return;
        };
        // A type with no declared fields has no field-level contract (CWTools declares the
        // path only, for example `script_constant`); reporting every field as unknown would
        // be noise.
        if !type_declares_fields(type_def) {
            return;
        }
        let label = Name::new(format!("{type_name} `{name}`"));
        // Subtype rules describe optional role blocks (character roles, event kinds, joint
        // focus parts), so the body is validated against the union of all subtype fields and
        // nested requiredness is not enforced for them.
        let mut shapes: Vec<&RuleShape> = vec![&type_def.rule];
        shapes.extend(type_def.subtypes.iter().map(|subtype| &subtype.rule));
        let mut problems: Vec<ValueProblem> = Vec::new();
        let arena = self.hir.arena();
        let schema = self.schema;
        // Nested cardinality is authoritative only for the type's own rule: subtype rules
        // are optional fragments whose required fields must not fire on bodies that use a
        // different role. Value types and unknown keys are checked against all shapes.
        collect_value_problems_for(
            &[&type_def.rule],
            arena,
            block,
            schema,
            ValueWalk {
                depth: 0,
                allow_unknown: false,
                report_cardinality: false,
                nested_cardinality: true,
            },
            &mut problems,
        );
        collect_value_problems_for(
            &shapes,
            arena,
            block,
            schema,
            ValueWalk {
                depth: 0,
                allow_unknown: false,
                report_cardinality: false,
                nested_cardinality: false,
            },
            &mut problems,
        );
        let mut seen = std::collections::HashSet::new();
        problems.retain(|problem| seen.insert(problem.clone()));
        for key in child_statements(arena, block).keys() {
            if shapes.iter().any(|shape| shape_accepts_key(shape, key)) || exempt_field(key) {
                continue;
            }
            if type_def
                .name_field
                .as_ref()
                .is_some_and(|field| field.as_str().eq_ignore_ascii_case(key))
            {
                continue;
            }
            problems.push(ValueProblem::Unknown {
                field: Name::new(key),
            });
        }
        self.push_value_problems(&label, problems, span);
    }
}

/// True when a content type declares any field in its own rule or one of its subtypes.
fn type_declares_fields(type_def: &tpd_config::TypeDef) -> bool {
    shape_declares_fields(&type_def.rule)
        || type_def
            .subtypes
            .iter()
            .any(|subtype| shape_declares_fields(&subtype.rule))
}

fn shape_declares_fields(shape: &RuleShape) -> bool {
    match shape {
        RuleShape::Block(block) => !block.fields.is_empty() || !block.items.is_empty(),
        RuleShape::Union(variants) => variants.iter().any(shape_declares_fields),
        RuleShape::Atom(_) => false,
    }
}
