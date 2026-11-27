//! Variant guard domination checks.

use std::collections::HashMap;

use tpd_project::{Clause, Condition, DimensionKind, Literal, WorldSpace};
use tpd_resolve::RefKind;

use crate::code::Code;
use crate::diagnostic::Diagnostic;

use super::{Check, CheckContext};

#[derive(Debug, Clone, Copy)]
pub(super) struct GuardDomination;

impl Check for GuardDomination {
    fn run(&self, context: &CheckContext<'_>, diagnostics: &mut Vec<Diagnostic>) {
        let world = context.world;
        let mut by_type: HashMap<&str, HashMap<&str, &Condition>> = HashMap::new();
        for definition in &context.resolved.definition_conditions {
            by_type
                .entry(definition.type_name.as_str())
                .or_default()
                .insert(definition.name.as_str(), &definition.condition);
        }
        if by_type.is_empty() {
            return;
        }
        for reference in &context.resolved.references {
            let RefKind::Type(type_name) = &reference.kind else {
                continue;
            };
            let Some(definitions) = by_type.get(type_name.as_str()) else {
                continue;
            };
            let Some(condition) = definitions.get(reference.target.as_str()) else {
                continue;
            };
            let condition = variant_condition(condition, world);
            if condition.is_unconditional() {
                continue;
            }
            let usage = variant_clause(&reference.condition, world);
            if condition.is_implied_by(&usage) {
                continue;
            }
            let missing = condition
                .first_uncovered(&usage)
                .cloned()
                .unwrap_or_default();
            let missing_description = Condition::from_clause(missing).describe(world);
            diagnostics.push(Diagnostic::warning(
                Code::GuardNotImplied,
                format!(
                    "reference to {type_name} `{}` is reachable in a world without its variant guard `{}` (missing: {missing_description})",
                    reference.target,
                    condition.describe(world)
                ),
                reference.site,
            ));
        }
    }
}

fn is_variant_literal(literal: &Literal, world: Option<&WorldSpace>) -> bool {
    match literal {
        Literal::Eq { dimension, .. } | Literal::Ne { dimension, .. } => {
            world.is_none_or(|world| {
                world
                    .dimension(dimension.as_str())
                    .is_some_and(|dimension| dimension.kind == DimensionKind::Dynamic)
            })
        }
        Literal::Opaque { .. } => false,
    }
}

fn variant_clause(clause: &Clause, world: Option<&WorldSpace>) -> Clause {
    Clause::new(
        clause
            .literals
            .iter()
            .filter(|literal| is_variant_literal(literal, world))
            .cloned()
            .collect(),
    )
}

fn variant_condition(condition: &Condition, world: Option<&WorldSpace>) -> Condition {
    // Alternatives are projected onto the variant dimensions, including alternatives that
    // project to the empty clause: an empty alternative means "available in every world" and
    // must keep that meaning. Dropping it would make the target look unavailable in worlds
    // the definition actually allows (for example focus trees that some content reloads at
    // run time regardless of the selection game rule).
    let alternatives: Vec<Clause> = condition
        .alternatives
        .iter()
        .map(|clause| variant_clause(clause, world))
        .collect();
    Condition::from_alternatives(alternatives)
}
