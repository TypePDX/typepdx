//! World facts implied by script conditions.
//!
//! The resolver records the conjunction under which a reference is reached. Besides `if` /
//! `else_if` limits, conditions themselves imply world facts: an `available`/`visible` block
//! holds when the definition runs, and trigger blocks apply short-circuit logic, so a later
//! alternative of `OR` is evaluated only when the earlier alternatives were false.
//!
//! The parser therefore walks lowered HIR and derives only facts it can prove: game rules and
//! DLCs become dimension literals, `has_focus_tree = T` becomes the world condition under
//! which `T` is loaded (recorded from `load_focus_tree` guards), and exactly negatable forms
//! (`NOT`, single-statement `AND`) provide the complement. Everything it cannot express is
//! dropped rather than guessed, so the resulting clause is always sound.

use std::collections::HashMap;

use tpd_hir::{HirArena, HirFile, HirId, HirNode, HirStatement};
use tpd_project::{Clause, Condition, Literal};
use tpd_span::Name;

/// Focus tree id -> condition under which `load_focus_tree` selects it.
pub(crate) type TreeConditions = HashMap<Name, Condition>;

/// Definition fields whose truth gates the definition's effects.
///
/// A decision that is not visible/available cannot be taken, an event whose trigger does not
/// hold does not fire, and a focus cannot be completed without its `available` block, so the
/// world facts in those blocks also guard every reference in the definition body. `activation`
/// is the 1.20 decision activation block; `enable` gates an AI strategy, whose focus lists are
/// only used while the strategy is enabled.
pub(super) const DEFINITION_GUARD_FIELDS: &[&str] = &[
    "available",
    "visible",
    "allowed",
    "possible",
    "trigger",
    "activation",
    "enable",
];

/// Guard of an `if` / `else_if` body: the conjunction of its `limit` conditions.
pub(crate) fn guard_from_if(
    hir: &HirFile,
    statement: &HirStatement,
    trees: &TreeConditions,
) -> Option<Clause> {
    let block = statement.block_id()?;
    let limit = hir.arena().field(block, "limit")?;
    let block = limit.block_id()?;
    Some(block_guard(hir, trees, block))
}

/// World facts that must hold when every statement of an `AND`-style block holds.
pub(super) fn block_guard(hir: &HirFile, trees: &TreeConditions, block: HirId) -> Clause {
    let arena = hir.arena();
    let mut clause = Clause::default();
    for (_, statement) in arena.statements(block) {
        clause = clause.merged(&implied_when_true(hir, trees, statement));
    }
    clause
}

/// World facts implied when `statement` evaluates to true.
///
/// The result may be empty (true, but no world fact is provable); it never over-approximates.
pub(super) fn implied_when_true(
    hir: &HirFile,
    trees: &TreeConditions,
    statement: &HirStatement,
) -> Clause {
    let arena = hir.arena();
    match key(statement).as_str() {
        "has_game_rule" => game_rule_clause(arena, statement, false),
        "has_dlc" => dlc_clause(statement, false),
        "has_focus_tree" => match statement.value.atom() {
            Some(tree) => trees
                .get(tree.name())
                .map_or_else(Clause::default, common_clause),
            None => Clause::default(),
        },
        "not" => single_child(arena, statement)
            .map(|child| implied_when_false(hir, trees, child))
            .unwrap_or_default(),
        "and" => statement
            .block_id()
            .map_or_else(Clause::default, |block| block_guard(hir, trees, block)),
        "always" => Clause::default(),
        _ => Clause::default(),
    }
}

/// World facts implied when `statement` evaluates to false.
///
/// Only forms whose truth is exactly characterisable contribute (a game-rule test, a focus
/// tree test with one selection alternative, a negation); anything else returns no facts.
pub(super) fn implied_when_false(
    hir: &HirFile,
    trees: &TreeConditions,
    statement: &HirStatement,
) -> Clause {
    let arena = hir.arena();
    match key(statement).as_str() {
        "has_game_rule" => game_rule_clause(arena, statement, true),
        "has_dlc" => dlc_clause(statement, true),
        "has_focus_tree" => match statement.value.atom() {
            Some(tree) => trees
                .get(tree.name())
                .map_or_else(Clause::default, negated_condition),
            None => Clause::default(),
        },
        "not" => single_child(arena, statement)
            .map(|child| implied_when_true(hir, trees, child))
            .unwrap_or_default(),
        "or" => statement.block_id().map_or_else(Clause::default, |block| {
            let mut clause = Clause::default();
            for (_, child) in arena.statements(block) {
                clause = clause.merged(&implied_when_false(hir, trees, child));
            }
            clause
        }),
        "and" => single_child(arena, statement)
            .map(|child| implied_when_false(hir, trees, child))
            .unwrap_or_default(),
        _ => Clause::default(),
    }
}

/// Facts common to every alternative of a condition (the conjunction all alternatives share).
pub(super) fn common_clause(condition: &Condition) -> Clause {
    let mut alternatives = condition.alternatives.iter();
    let Some(first) = alternatives.next() else {
        return Clause::default();
    };
    let mut common = first.clone();
    for alternative in alternatives {
        common
            .literals
            .retain(|literal| alternative.literals.contains(literal));
    }
    common
}

/// Conjunction of the negations of every literal when the condition has exactly one
/// alternative; otherwise no fact can be expressed as a conjunction.
fn negated_condition(condition: &Condition) -> Clause {
    if condition.alternatives.len() != 1 {
        return Clause::default();
    }
    let mut clause = Clause::default();
    for literal in &condition.alternatives[0].literals {
        match literal {
            Literal::Eq { .. } | Literal::Ne { .. } => clause.push(literal.negated()),
            Literal::Opaque { .. } => return Clause::default(),
        }
    }
    clause
}

fn game_rule_clause(arena: &HirArena, statement: &HirStatement, negated: bool) -> Clause {
    let Some(block) = statement.block_id() else {
        return Clause::default();
    };
    let (Some(rule), Some(option)) = (
        field_atom(arena, block, "rule"),
        field_atom(arena, block, "option"),
    ) else {
        return Clause::default();
    };
    // The engine compares game rule names and options case-insensitively.
    let literal = Literal::Eq {
        dimension: Name::new(rule.as_str().to_ascii_lowercase()),
        value: Name::new(option.as_str().to_ascii_lowercase()),
    };
    Clause::new(vec![if negated { literal.negated() } else { literal }])
}

fn dlc_clause(statement: &HirStatement, negated: bool) -> Clause {
    let Some(name) = statement.value.atom() else {
        return Clause::default();
    };
    if name.is_empty() {
        return Clause::default();
    }
    let literal = Literal::Eq {
        dimension: Name::new(format!("dlc:{}", name.as_str())),
        value: Name::new("yes"),
    };
    Clause::new(vec![if negated { literal.negated() } else { literal }])
}

fn single_child<'a>(arena: &'a HirArena, statement: &'a HirStatement) -> Option<&'a HirStatement> {
    let block = statement.block_id()?;
    let mut statements = arena.statements(block);
    let (_, first) = statements.next()?;
    statements.next().is_none().then_some(first)
}

fn field_atom(arena: &HirArena, block: HirId, key: &str) -> Option<Name> {
    arena
        .field_atom(block, key)
        .map(|atom| atom.name().clone())
        .filter(|name| !name.is_empty())
}

fn key(statement: &HirStatement) -> String {
    statement
        .schema_key
        .as_deref()
        .unwrap_or(statement.key.as_str())
        .to_ascii_lowercase()
}

/// True for a block whose child context is trigger evaluation.
pub(super) fn condition_block(arena: &HirArena, block: HirId) -> bool {
    matches!(
        arena.node(block),
        Some(HirNode::Block(block)) if block.context == tpd_hir::Context::Trigger
    )
}

/// True for a statement whose block is an alternative list (`OR`).
pub(super) fn alternatives(statement: &HirStatement) -> bool {
    key(statement) == "or"
}

/// True for a statement that is a definition guard field (`available`, `visible`, ...).
pub(super) fn definition_guard_field(statement: &HirStatement) -> bool {
    DEFINITION_GUARD_FIELDS
        .iter()
        .any(|field| statement.key.as_str().eq_ignore_ascii_case(field))
}
