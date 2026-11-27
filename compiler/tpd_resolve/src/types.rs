//! Resolution result types.

use std::collections::{BTreeMap, HashSet};

use tpd_hir::CallKind;
use tpd_hir::Context as HirContext;
use tpd_project::{Clause, Condition};
use tpd_span::{FileSpan, Name};

/// Kind of a reference discovered in script.
#[derive(Debug, Clone, Eq, PartialEq, Hash, PartialOrd, Ord)]
pub enum RefKind {
    /// Definition of the given content type (`focus`, `idea`, `event`, ...).
    Type(Name),
    /// Value of a generated enum (`dlc`, ...).
    Enum(Name),
    /// Numeric state id.
    StateId,
    /// Localisation key.
    Localisation,
    /// GFX sprite name.
    Gfx,
    /// Variable reference (`var:name` / `temp_var:name`).
    Variable,
}

impl RefKind {
    /// Short label used in reports.
    #[must_use]
    pub fn label(&self) -> &str {
        match self {
            Self::Type(name) | Self::Enum(name) => name.as_str(),
            Self::StateId => "state_id",
            Self::Localisation => "localisation",
            Self::Gfx => "sprite",
            Self::Variable => "variable",
        }
    }

    /// True when occurrences must stay separate per guard condition.
    ///
    /// Variant-guard checking (`TPD3001`) compares the world condition of each focus
    /// reference, so focus references are deduplicated per guard. Every other check —
    /// undefined references, localisation keys, sprites, enums — asks only whether the
    /// target exists, so occurrences under different guards are aggregated and the report
    /// does not split one target into many guard-specific rows.
    #[must_use]
    pub fn guard_sensitive(&self) -> bool {
        matches!(self, Self::Type(name) if name.as_str() == "focus" || name.as_str() == "shared_focus")
    }
}

/// One deduplicated reference occurrence.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct Reference {
    /// Reference kind.
    pub kind: RefKind,
    /// Referenced name or id.
    pub target: Name,
    /// Guard under which the reference is reached.
    pub condition: Clause,
    /// File and byte range of the first occurrence.
    pub site: FileSpan,
    /// Number of occurrences of the same reference under the same guard.
    pub count: usize,
}

/// One focus definition and its prerequisite edges.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct FocusNode {
    /// Focus tree id; `None` for shared focus definitions outside a tree.
    pub tree_id: Option<Name>,
    /// Focus id.
    pub id: Name,
    /// Prerequisite focus ids from `prerequisite = { focus = ... }` blocks.
    pub prerequisites: Vec<Name>,
    /// File and byte range of the definition.
    pub site: FileSpan,
}

/// Flag scope kinds tracked by the resolver.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash, PartialOrd, Ord)]
pub enum FlagKind {
    /// `*_country_flag`.
    Country,
    /// `*_global_flag`.
    Global,
    /// `*_state_flag`.
    State,
    /// `*_character_flag`.
    Character,
    /// `*_unit_leader_flag`.
    UnitLeader,
}

impl FlagKind {
    /// Stable label used in reports.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Country => "country",
            Self::Global => "global",
            Self::State => "state",
            Self::Character => "character",
            Self::UnitLeader => "unit_leader",
        }
    }
}

/// Flag identity used for read/write matching.
pub type FlagKey = (FlagKind, Name);

/// One flag write (`set_*_flag`).
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct FlagWrite {
    /// Flag kind.
    pub kind: FlagKind,
    /// Flag name.
    pub name: Name,
    /// File and byte range of the statement.
    pub site: FileSpan,
}

/// One flag read site (`has_*_flag`).
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct FlagRead {
    /// Flag kind.
    pub kind: FlagKind,
    /// Flag name.
    pub name: Name,
    /// File and byte range of the statement.
    pub site: FileSpan,
}

/// Expected argument shape of a call.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash)]
pub enum ShapeExpectation {
    /// Atom only.
    Atom,
    /// Block only.
    Block,
    /// Either form.
    AtomOrBlock,
    /// Schema shape could not be classified.
    Unknown,
}

impl ShapeExpectation {
    /// Stable label used in reports.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Atom => "atom",
            Self::Block => "block",
            Self::AtomOrBlock => "atom|block",
            Self::Unknown => "unknown",
        }
    }
}

/// Actual argument form seen in script.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash)]
pub enum ShapeActual {
    /// Scalar value.
    Atom,
    /// Block value.
    Block,
    /// No value at all.
    Missing,
}

impl ShapeActual {
    /// Stable label used in reports.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Atom => "atom",
            Self::Block => "block",
            Self::Missing => "missing",
        }
    }
}

/// One effect/trigger argument shape mismatch.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct ShapeViolation {
    /// Function name.
    pub name: Name,
    /// Expected argument form.
    pub expected: ShapeExpectation,
    /// Actual argument form.
    pub actual: ShapeActual,
    /// File and byte range of the statement.
    pub site: FileSpan,
    /// Number of occurrences.
    pub count: usize,
}

/// Availability condition of a definition (e.g. a focus in a variant tree).
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct DefinitionCondition {
    /// Definition type (`focus`, ...).
    pub type_name: Name,
    /// Definition name.
    pub name: Name,
    /// Condition under which the definition is active (DNF).
    pub condition: Condition,
}

/// One deduplicated unknown call.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct UnknownCall {
    /// Unknown name.
    pub name: Name,
    /// HIR context (`Effect` or `Trigger`).
    pub context: HirContext,
    /// File and byte range of the first occurrence.
    pub site: FileSpan,
    /// Number of occurrences.
    pub count: usize,
}

/// One scope mismatch: a call in a known scope no overload accepts.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct ScopeViolation {
    /// Function name.
    pub name: Name,
    /// Call kind.
    pub kind: CallKind,
    /// Current scope.
    pub scope: Name,
    /// Scopes accepted by the schema overloads.
    pub accepted_scopes: Vec<Name>,
    /// File and byte range of the first occurrence.
    pub site: FileSpan,
    /// Number of occurrences.
    pub count: usize,
}

/// Kind of a schema value issue.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash)]
pub enum ValueIssueKind {
    /// Field not declared by the schema rule for this block.
    UnknownField,
    /// Atom value has the wrong type, range or value set membership.
    ValueType,
    /// Random weight or AI chance is not numeric.
    Weight,
}

/// One use of a DLC-requiring effect/trigger without a `has_dlc` guard.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct DlcUse {
    /// Call name.
    pub name: Name,
    /// Required DLC.
    pub dlc: Name,
    /// File and byte range of the call.
    pub site: FileSpan,
}

/// One schema value issue (unknown field, value type or weight).
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct ValueIssue {
    /// Issue kind.
    pub kind: ValueIssueKind,
    /// Call name or definition label.
    pub name: Name,
    /// Offending field.
    pub field: Name,
    /// Expected form (`declared field`, `int`, `value of value_set x`, ...).
    pub expected: String,
    /// Observed value or field name.
    pub actual: String,
    /// Number of blocks with this issue.
    pub count: usize,
    /// File and byte range of the first occurrence.
    pub site: FileSpan,
}

/// One field cardinality violation.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct CardinalityViolation {
    /// Call name or definition label (`focus \`GER_x\``).
    pub name: Name,
    /// Offending field key.
    pub field: Name,
    /// Minimum allowed occurrences.
    pub min: u32,
    /// Maximum allowed occurrences; `None` means unbounded.
    pub max: Option<u32>,
    /// Highest observed occurrence count.
    pub actual: usize,
    /// Number of blocks with this violation.
    pub count: usize,
    /// File and byte range of the first occurrence.
    pub site: FileSpan,
}

/// Resolution statistics.
#[derive(Debug, Clone, Copy, Default, Eq, PartialEq)]
pub struct ResolveStats {
    /// Files parsed by the content pass.
    pub files_parsed: usize,
    /// Files with syntax errors.
    pub files_with_syntax_errors: usize,
    /// Built-in effect call occurrences.
    pub effect_calls: usize,
    /// Built-in trigger call occurrences.
    pub trigger_calls: usize,
    /// Scripted effect/trigger call occurrences.
    pub scripted_calls: usize,
    /// Distinct unknown names.
    pub unknown_calls: usize,
    /// Distinct references.
    pub references: usize,
    /// Distinct scope violations.
    pub scope_violations: usize,
    /// Distinct field cardinality violations.
    pub cardinality_violations: usize,
    /// Distinct schema value issues.
    pub value_issues: usize,
    /// Distinct unguarded DLC-requiring calls.
    pub dlc_uses: usize,
}

/// Result of resolving a project.
#[derive(Debug, Clone, Default)]
pub struct ResolvedProject {
    /// Call counts by raw key.
    pub function_counts: BTreeMap<Name, usize>,
    /// Deduplicated unknown calls.
    pub unknown_calls: Vec<UnknownCall>,
    /// Deduplicated scope violations.
    pub scope_violations: Vec<ScopeViolation>,
    /// Deduplicated references.
    pub references: Vec<Reference>,
    /// Definition availability conditions.
    pub definition_conditions: Vec<DefinitionCondition>,
    /// Focus definitions with prerequisite edges.
    pub focus_nodes: Vec<FocusNode>,
    /// Scripted effects/triggers that are actually called.
    pub called_scripted: HashSet<Name>,
    /// Flag writes.
    pub flag_writes: Vec<FlagWrite>,
    /// Flag read identities.
    pub flag_reads: HashSet<FlagKey>,
    /// Flag read sites.
    pub flag_read_sites: Vec<FlagRead>,
    /// Argument shape mismatches.
    pub shape_violations: Vec<ShapeViolation>,
    /// Field cardinality violations from schema rules.
    pub cardinality_violations: Vec<CardinalityViolation>,
    /// Unknown fields, value type errors and invalid weights.
    pub value_issues: Vec<ValueIssue>,
    /// Calls to DLC-gated effects/triggers without a `has_dlc` guard nearby.
    pub dlc_uses: Vec<DlcUse>,
    /// Statistics.
    pub stats: ResolveStats,
}

impl ResolvedProject {
    /// Reference counts by kind label, sorted by descending count.
    #[must_use]
    pub fn reference_counts(&self) -> Vec<(&str, usize)> {
        let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
        for reference in &self.references {
            *counts.entry(reference.kind.label()).or_insert(0) += reference.count;
        }
        sorted_counts(counts)
    }

    /// Unknown names with occurrence counts, sorted by descending count.
    #[must_use]
    pub fn unknown_by_name(&self) -> Vec<(&str, usize)> {
        let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
        for call in &self.unknown_calls {
            *counts.entry(call.name.as_str()).or_insert(0) += call.count;
        }
        sorted_counts(counts)
    }

    /// Scope violations with occurrence counts, sorted by descending count.
    #[must_use]
    pub fn violations_by_name(&self) -> Vec<(&str, usize)> {
        let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
        for violation in &self.scope_violations {
            *counts.entry(violation.name.as_str()).or_insert(0) += violation.count;
        }
        sorted_counts(counts)
    }
}

fn sorted_counts(counts: BTreeMap<&str, usize>) -> Vec<(&str, usize)> {
    let mut counts: Vec<(&str, usize)> = counts.into_iter().collect();
    counts.sort_by(|left, right| right.1.cmp(&left.1).then_with(|| left.0.cmp(right.0)));
    counts
}
