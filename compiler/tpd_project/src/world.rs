//! World configuration space and guard conditions.
//!
//! A world assigns a value to each configuration dimension:
//!
//! - **dynamic** dimensions are game rules from `common/game_rules/*.txt`;
//! - **static** dimensions are DLC presence, loaded mods and the game version.
//!
//! Guards are represented as a DNF of [`Clause`]s. This lets the checker prove
//! `use implies defined` symbolically and report a counterexample instead of enumerating
//! the (large) configuration space.

use indexmap::IndexMap;
use tpd_config::Schema;
use tpd_span::Name;
use tpd_syntax::{AstNode, Block, SourceFile, parse_pdx};

use crate::error::ProjectError;
use crate::project::Project;

/// Kind of a configuration dimension.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash)]
pub enum DimensionKind {
    /// Fixed by the installation or launcher (DLCs, mods, game version).
    Static,
    /// Chosen by the player through a game rule.
    Dynamic,
}

/// One configuration dimension.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct Dimension {
    /// Stable id (`TAG_focus_tree_selection`, `dlc:No Step Back`, `mod:...`).
    pub id: Name,
    /// Dimension kind.
    pub kind: DimensionKind,
    /// Possible values; the first value is the implicit default when none is declared.
    pub values: Vec<Name>,
    /// Declared default value.
    pub default: Option<Name>,
    /// DLC required for the rule to be selectable.
    pub required_dlc: Option<Name>,
}

impl Dimension {
    /// True when the dimension only accepts `yes`/`no`.
    #[must_use]
    pub fn is_boolean(&self) -> bool {
        self.values.len() == 2
            && self
                .values
                .iter()
                .all(|value| value == "yes" || value == "no")
    }
}

/// The configuration space of a project.
#[derive(Debug, Clone, Default, Eq, PartialEq)]
pub struct WorldSpace {
    /// Dimensions in discovery order.
    pub dimensions: IndexMap<Name, Dimension>,
}

impl WorldSpace {
    /// Builds the world space of a project.
    ///
    /// # Errors
    ///
    /// Fails when a game-rule file cannot be read.
    pub fn from_project(project: &Project, schema: &Schema) -> Result<Self, ProjectError> {
        let mut space = Self::default();
        for file in project.overlay.effective_files() {
            let relative = file.relative.as_str();
            if !relative.starts_with("common/game_rules/") || !relative.ends_with(".txt") {
                continue;
            }
            let bytes = std::fs::read(&file.path).map_err(|source| ProjectError::Io {
                path: file.path.clone(),
                source,
            })?;
            for dimension in parse_game_rules(&bytes) {
                space.dimensions.insert(dimension.id.clone(), dimension);
            }
        }

        if let Some(dlcs) = schema.enums.get("dlc") {
            for dlc in dlcs {
                let id = Name::new(format!("dlc:{dlc}"));
                space.dimensions.insert(
                    id.clone(),
                    Dimension {
                        id,
                        kind: DimensionKind::Static,
                        values: vec![Name::new("yes"), Name::new("no")],
                        default: Some(Name::new("no")),
                        required_dlc: None,
                    },
                );
            }
        }
        for module in &project.mods {
            let id = Name::new(format!("mod:{}", module.descriptor.name));
            space.dimensions.insert(
                id.clone(),
                Dimension {
                    id,
                    kind: DimensionKind::Static,
                    values: vec![Name::new("yes"), Name::new("no")],
                    default: Some(Name::new("yes")),
                    required_dlc: None,
                },
            );
        }
        if let Some(version) = &project.game.version {
            space.dimensions.insert(
                Name::new("game_version"),
                Dimension {
                    id: Name::new("game_version"),
                    kind: DimensionKind::Static,
                    values: vec![version.clone()],
                    default: Some(version.clone()),
                    required_dlc: None,
                },
            );
        }
        Ok(space)
    }

    /// Looks up a dimension by id.
    ///
    /// Script compares game rule names case-insensitively, so the lookup is
    /// case-insensitive as well.
    #[must_use]
    pub fn dimension(&self, id: &str) -> Option<&Dimension> {
        self.dimensions.get(id).or_else(|| {
            self.dimensions
                .iter()
                .find(|(name, _)| name.as_str().eq_ignore_ascii_case(id))
                .map(|(_, dimension)| dimension)
        })
    }

    /// Number of dynamic dimensions (game rules).
    #[must_use]
    pub fn dynamic_count(&self) -> usize {
        self.dimensions
            .values()
            .filter(|dimension| dimension.kind == DimensionKind::Dynamic)
            .count()
    }

    /// Size of the full configuration space, saturating at `u128::MAX`.
    #[must_use]
    pub fn world_count(&self) -> u128 {
        self.dimensions
            .values()
            .map(|dimension| dimension.values.len().max(1) as u128)
            .try_fold(1_u128, u128::checked_mul)
            .unwrap_or(u128::MAX)
    }

    /// Human-readable description of one literal.
    #[must_use]
    pub fn describe_literal(&self, literal: &Literal) -> String {
        match literal {
            Literal::Eq { dimension, value } => format!("{dimension} = {value}"),
            Literal::Ne { dimension, value } => format!("{dimension} != {value}"),
            Literal::Opaque { atom, positive } => {
                if *positive {
                    atom.to_string()
                } else {
                    format!("not {atom}")
                }
            }
        }
    }
}

fn parse_game_rules(bytes: &[u8]) -> Vec<Dimension> {
    let parse = parse_pdx(bytes);
    let Some(source) = SourceFile::cast(parse.syntax()) else {
        return Vec::new();
    };
    let mut dimensions = Vec::new();
    for rule in source.statements() {
        let Some(rule_name) = rule.key_token() else {
            continue;
        };
        let Some(block) = rule.block() else {
            continue;
        };
        let mut values = Vec::new();
        let mut default = None;
        let mut required_dlc = None;
        for child in block.statements() {
            let Some(key) = child.key_token() else {
                continue;
            };
            match key.text() {
                "option" => {
                    if let Some(name) = child
                        .block()
                        .and_then(|block| field_atom(&block, "name"))
                        .or_else(|| child.value().map(|value| clean_value(&value.text())))
                    {
                        values.push(name);
                    }
                }
                "default" => {
                    default = child
                        .block()
                        .and_then(|block| field_atom(&block, "name"))
                        .or_else(|| child.value().map(|value| clean_value(&value.text())));
                }
                "required_dlc" => {
                    required_dlc = child
                        .value()
                        .map(|value| clean_value(&value.text()))
                        .filter(|value| !value.is_empty());
                }
                _ => {}
            }
        }
        values.retain(|value| !value.is_empty());
        if values.is_empty() {
            continue;
        }
        dimensions.push(Dimension {
            id: Name::new(rule_name.text()),
            kind: DimensionKind::Dynamic,
            values,
            default,
            required_dlc,
        });
    }
    dimensions.sort_by(|left, right| left.id.cmp(&right.id));
    dimensions
}

fn field_atom(block: &Block, key: &str) -> Option<Name> {
    block
        .statements()
        .find(|statement| statement.key_is(key))
        .and_then(|statement| statement.value())
        .map(|value| clean_value(&value.text()))
        .filter(|value| !value.is_empty())
}

fn clean_value(raw: &str) -> Name {
    let trimmed = raw.trim();
    let unquoted = trimmed
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or(trimmed);
    Name::new(unquoted.trim())
}

/// One conjunction literal over world dimensions.
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub enum Literal {
    /// `dimension = value`.
    Eq {
        /// Dimension id.
        dimension: Name,
        /// Required value.
        value: Name,
    },
    /// `dimension != value`.
    Ne {
        /// Dimension id.
        dimension: Name,
        /// Excluded value.
        value: Name,
    },
    /// Opaque boolean atom (gameplay state, trigger we cannot model symbolically).
    Opaque {
        /// Atom text.
        atom: Name,
        /// Whether the atom must hold.
        positive: bool,
    },
}

impl Literal {
    /// Logical negation (simple literals only).
    #[must_use]
    pub fn negated(&self) -> Self {
        match self {
            Self::Eq { dimension, value } => Self::Ne {
                dimension: dimension.clone(),
                value: value.clone(),
            },
            Self::Ne { dimension, value } => Self::Eq {
                dimension: dimension.clone(),
                value: value.clone(),
            },
            Self::Opaque { atom, positive } => Self::Opaque {
                atom: atom.clone(),
                positive: !positive,
            },
        }
    }
}

/// A conjunction of literals.
#[derive(Debug, Clone, Default, Eq, PartialEq, Hash)]
pub struct Clause {
    /// Literals.
    pub literals: Vec<Literal>,
}

impl Clause {
    /// Builds a clause from literals.
    #[must_use]
    pub fn new(literals: Vec<Literal>) -> Self {
        Self { literals }
    }

    /// True when there is nothing to check.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.literals.is_empty()
    }

    /// Adds a literal, keeping clause literals unique.
    pub fn push(&mut self, literal: Literal) {
        if !self.literals.contains(&literal) {
            self.literals.push(literal);
        }
    }

    /// Conjunction of two clauses.
    #[must_use]
    pub fn merged(&self, other: &Self) -> Self {
        let mut merged = self.clone();
        for literal in &other.literals {
            merged.push(literal.clone());
        }
        merged
    }

    /// True when this clause implies `other` (syntactic coverage).
    #[must_use]
    pub fn implies(&self, other: &Self) -> bool {
        other.literals.iter().all(|target| match target {
            Literal::Eq { dimension, value } => self.literals.iter().any(|literal| {
                matches!(
                    literal,
                    Literal::Eq { dimension: candidate_dimension, value: candidate_value }
                        if candidate_dimension == dimension && candidate_value == value
                )
            }),
            Literal::Ne { dimension, value } => self.literals.iter().any(|literal| match literal {
                Literal::Ne {
                    dimension: candidate_dimension,
                    value: candidate_value,
                } => candidate_dimension == dimension && candidate_value == value,
                Literal::Eq {
                    dimension: candidate_dimension,
                    value: candidate_value,
                } => candidate_dimension == dimension && candidate_value != value,
                Literal::Opaque { .. } => false,
            }),
            Literal::Opaque { atom, positive } => self.literals.iter().any(|literal| {
                matches!(
                    literal,
                    Literal::Opaque { atom: candidate_atom, positive: candidate_positive }
                        if candidate_atom == atom && candidate_positive == positive
                )
            }),
        })
    }
}

/// A disjunction of [`Clause`]s (DNF).
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct Condition {
    /// Alternative clauses; satisfying any one satisfies the condition.
    pub alternatives: Vec<Clause>,
}

impl Condition {
    /// Condition that is always true.
    #[must_use]
    pub fn unconditional() -> Self {
        Self {
            alternatives: vec![Clause::default()],
        }
    }

    /// Condition from one clause.
    #[must_use]
    pub fn from_clause(clause: Clause) -> Self {
        Self {
            alternatives: vec![clause],
        }
    }

    /// Condition from several alternatives; no alternatives means "always true".
    #[must_use]
    pub fn from_alternatives(alternatives: Vec<Clause>) -> Self {
        if alternatives.is_empty() {
            Self::unconditional()
        } else {
            Self { alternatives }
        }
    }

    /// True when the condition has no constraints.
    #[must_use]
    pub fn is_unconditional(&self) -> bool {
        self.alternatives.len() == 1 && self.alternatives[0].is_empty()
    }

    /// True when a concrete clause (usage context) implies this condition.
    #[must_use]
    pub fn is_implied_by(&self, clause: &Clause) -> bool {
        self.is_unconditional()
            || self
                .alternatives
                .iter()
                .any(|alternative| clause.implies(alternative))
    }

    /// Alternative not implied by `clause`.
    #[must_use]
    pub fn first_uncovered(&self, clause: &Clause) -> Option<&Clause> {
        self.alternatives
            .iter()
            .find(|alternative| !clause.implies(alternative))
    }

    /// Human-readable description (alternatives joined with `or`).
    #[must_use]
    pub fn describe(&self, world: Option<&WorldSpace>) -> String {
        if self.is_unconditional() {
            return "always".to_owned();
        }
        self.alternatives
            .iter()
            .map(|clause| {
                clause
                    .literals
                    .iter()
                    .map(|literal| match world {
                        Some(world) => world.describe_literal(literal),
                        None => literal.describe_bare(),
                    })
                    .collect::<Vec<_>>()
                    .join(" and ")
            })
            .collect::<Vec<_>>()
            .join(" or ")
    }
}

impl Literal {
    /// Description without a world context.
    fn describe_bare(&self) -> String {
        match self {
            Self::Eq { dimension, value } => format!("{dimension} = {value}"),
            Self::Ne { dimension, value } => format!("{dimension} != {value}"),
            Self::Opaque { atom, positive } => {
                if *positive {
                    atom.to_string()
                } else {
                    format!("not {atom}")
                }
            }
        }
    }
}
