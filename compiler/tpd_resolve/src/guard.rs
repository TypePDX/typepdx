//! Guard conditions extracted from `limit` blocks.
//!
//! The resolver records the conjunction under which a reference is reached. `if` /
//! `else_if` blocks provide that conjunction: their `limit = { ... }` block is parsed into a
//! [`Clause`]. Game rules and DLCs become dimension literals; anything else becomes an
//! opaque atom, which the availability check treats conservatively.
//!
//! The guard parser reads the lowered HIR, so it sees the same cleaned atoms and child
//! statements the rest of the walker sees and never re-casts syntax nodes.

use tpd_hir::{HirArena, HirFile, HirId, HirStatement, HirValue};
use tpd_project::{Clause, Literal};
use tpd_span::Name;

/// Extracts the guard clause of an `if` / `else_if` statement.
pub(crate) fn guard_from_if(hir: &HirFile, statement: &HirStatement) -> Option<Clause> {
    let block = statement.block_id()?;
    let limit = hir.arena().field(block, "limit")?;
    Some(parse_guard_block(hir.arena(), limit.block_id()?))
}

fn parse_guard_block(arena: &HirArena, block: HirId) -> Clause {
    let mut clause = Clause::default();
    for (_, statement) in arena.statements(block) {
        parse_guard_statement(arena, statement, &mut clause);
    }
    clause
}

fn parse_guard_statement(arena: &HirArena, statement: &HirStatement, clause: &mut Clause) {
    match statement.key.as_str() {
        "has_game_rule" => {
            let mut parsed = false;
            if let Some(block) = statement.block_id()
                && let (Some(rule), Some(option)) = (
                    field_atom(arena, block, "rule"),
                    field_atom(arena, block, "option"),
                )
            {
                // The engine compares game rule names and options case-insensitively.
                clause.push(Literal::Eq {
                    dimension: Name::new(rule.as_str().to_ascii_lowercase()),
                    value: Name::new(option.as_str().to_ascii_lowercase()),
                });
                parsed = true;
            }
            if !parsed {
                clause.push(Literal::Opaque {
                    atom: Name::new("has_game_rule"),
                    positive: true,
                });
            }
        }
        "has_dlc" => {
            if let HirValue::Atom(atom) = &statement.value {
                clause.push(Literal::Eq {
                    dimension: Name::new(format!("dlc:{}", atom.as_str())),
                    value: Name::new("yes"),
                });
            }
        }
        "NOT" => {
            if let Some(block) = statement.block_id() {
                let inner = parse_guard_block(arena, block);
                for literal in inner.literals {
                    clause.push(literal.negated());
                }
            }
        }
        "AND" => {
            if let Some(block) = statement.block_id() {
                let inner = parse_guard_block(arena, block);
                for literal in inner.literals {
                    clause.push(literal);
                }
            }
        }
        "OR" => {
            let atoms = statement
                .block_id()
                .map(|block| {
                    arena
                        .statements(block)
                        .map(|(_, statement)| statement.key.as_str())
                        .collect::<Vec<_>>()
                        .join(",")
                })
                .unwrap_or_default();
            clause.push(Literal::Opaque {
                atom: Name::new(format!("OR({atoms})")),
                positive: true,
            });
        }
        other => {
            let atom = if let HirValue::Atom(atom) = &statement.value {
                format!("{other} = {}", atom.as_str())
            } else {
                other.to_owned()
            };
            clause.push(Literal::Opaque {
                atom: Name::new(atom),
                positive: true,
            });
        }
    }
}

fn field_atom(arena: &HirArena, block: HirId, key: &str) -> Option<Name> {
    arena
        .field_atom(block, key)
        .map(|atom| atom.name().clone())
        .filter(|name| !name.is_empty())
}
