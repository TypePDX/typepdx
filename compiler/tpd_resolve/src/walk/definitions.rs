//! Definition-level rules driven by the definition-type map: field cardinality and value
//! rules of content definitions.

use std::collections::HashSet;

use tpd_config::RuleShape;
use tpd_hir::{HirId, HirStatement, HirValue};
use tpd_span::{FileSpan, Name, Span};

use super::Walker;
use super::shapes::{
    ValueProblem, ValueWalk, child_key_counts, child_statements, collect_cardinality,
    collect_declared, collect_value_problems, exempt_field,
};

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
                collect_cardinality(&subtype.rule, &counts, &mut violations);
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
    pub(super) fn check_definition_value_rules(
        &mut self,
        statement: &HirStatement,
        type_name: &Name,
        name: &Name,
        block: HirId,
        span: Span,
    ) {
        let Some(type_def) = self.schema.types.get(type_name) else {
            return;
        };
        let label = Name::new(format!("{type_name} `{name}`"));
        let mut shapes: Vec<&RuleShape> = vec![&type_def.rule];
        for subtype in &type_def.subtypes {
            if subtype
                .type_key_filter
                .iter()
                .any(|filter| filter.as_str() == statement.key.as_str())
            {
                shapes.push(&subtype.rule);
            }
        }
        let mut declared: HashSet<String> = HashSet::new();
        let mut wildcard = false;
        if let Some(name_field) = &type_def.name_field {
            declared.insert(name_field.as_str().to_ascii_lowercase());
        }
        for shape in &shapes {
            collect_declared(shape, &mut declared, &mut wildcard);
        }
        let mut problems: Vec<ValueProblem> = Vec::new();
        let arena = self.hir.arena();
        let schema = self.schema;
        for shape in &shapes {
            collect_value_problems(
                shape,
                arena,
                block,
                schema,
                ValueWalk {
                    depth: 0,
                    allow_unknown: false,
                    report_cardinality: false,
                },
                &mut problems,
            );
        }
        if !wildcard {
            for key in child_statements(arena, block).keys() {
                if !declared.contains(key) && !exempt_field(key) {
                    problems.push(ValueProblem::Unknown {
                        field: Name::new(key),
                    });
                }
            }
        }
        self.push_value_problems(&label, problems, span);
    }
}
