//! Heuristic keyword tables used by lowering.
//!
//! PDX script has no declaration of which keys are trigger fields, effect fields, scope
//! keywords or weight containers; the engine knows by position. The tables below are the
//! single source of that knowledge in TypePDX. Each table has a narrow predicate so call
//! sites never compare literals directly.

use crate::Scope;

/// Scope keywords that introduce a nested scope (`ROOT`, `FROM.FROM`, ...).
///
/// `PREVPREV` and up are distinct spellings the engine understands, not dotted chains, so
/// they are listed next to `PREV`.
const SCOPE_KEYWORDS: &[&str] = &[
    "ROOT",
    "FROM",
    "PREV",
    "PREVPREV",
    "PREVPREVPREV",
    "PREVPREVPREVPREV",
    "THIS",
    "OWNER",
    "CONTROLLER",
    "OCCUPIED",
    "CAPITAL",
    "OVERLORD",
    "CAPITAL_SCOPE",
    "FACTION",
    "LEADER",
    "TARGET",
];

/// Keys whose block is always a trigger block.
const TRIGGER_FIELDS: &[&str] = &[
    "trigger",
    "available",
    "visible",
    "allowed",
    "potential",
    "limit",
    "cancel",
    "allow_branch",
    "allowed_civil_war",
    "target_trigger",
    "abort_trigger",
    "complete_trigger",
    "remove_trigger",
    "available_if_capitulated",
    "is_valid",
    "can_be_fired",
    "historical_ai",
    "trigger_for",
    "bypass",
    "cancellation_trigger",
    "option_trigger",
    "enable",
    "can_take_level",
    "trigger_else",
];

/// Keys whose block is always an effect block.
const EFFECT_FIELDS: &[&str] = &[
    "effect",
    "immediate",
    "completion_reward",
    "complete_effect",
    "select_effect",
    "cancel_effect",
    "bypass_effect",
    "on_uncomplete",
    "remove_effect",
    "timeout_effect",
    "on_startup",
    "option",
    "on_activate",
    "on_complete",
    "on_timeout",
    "on_cancel",
    "on_daily",
    "on_weekly",
    "on_monthly",
    "on_war",
    "on_peace",
];

/// Keys whose numeric children are weights rather than state ids.
const WEIGHT_CONTAINERS: &[&str] = &["random", "random_list", "weighted_random"];

/// Scope names that can be written literally as block keys.
const LITERAL_SCOPES: &[(&str, &str)] = &[
    ("state", "state"),
    ("country", "country"),
    ("character", "character"),
    ("unit_leader", "unit_leader"),
    ("operative", "operative"),
    (
        "military_industrial_organization",
        "military_industrial_organization",
    ),
    ("faction", "faction"),
];

/// True for a scope keyword or a dotted chain of scope keywords (`from.ROOT`).
#[must_use]
pub fn is_scope_keyword(name: &str) -> bool {
    if name.starts_with("event_target:") {
        return true;
    }
    let mut parts = name.split('.');
    let mut saw_part = false;
    for part in parts.by_ref() {
        saw_part = true;
        if part.is_empty() {
            continue;
        }
        if !SCOPE_KEYWORDS
            .iter()
            .any(|keyword| keyword.eq_ignore_ascii_case(part))
        {
            return false;
        }
    }
    saw_part
}

/// True for keys whose block is always a trigger.
#[must_use]
pub fn is_trigger_field(name: &str) -> bool {
    TRIGGER_FIELDS.contains(&name)
}

/// True for keys whose block is always an effect.
#[must_use]
pub fn is_effect_field(name: &str) -> bool {
    EFFECT_FIELDS.contains(&name)
}

/// True for keys whose numeric children are weights.
#[must_use]
pub fn is_weight_container(name: &str) -> bool {
    WEIGHT_CONTAINERS
        .iter()
        .any(|container| container.eq_ignore_ascii_case(name))
}

/// Scope implied by a block key: `870 = { ... }` is a state, `GER = { ... }` is a country,
/// and literal scope names map to their scope.
#[must_use]
pub fn scope_for_block_key(name: &str) -> Option<Scope> {
    if !name.is_empty() && name.chars().all(|character| character.is_ascii_digit()) {
        return Some(Scope::known("state"));
    }
    if name.len() == 3 && name.chars().all(|character| character.is_ascii_uppercase()) {
        return Some(Scope::known("country"));
    }
    literal_scope(name)
}

/// Scope implied by a literal scope name.
pub(crate) fn literal_scope(name: &str) -> Option<Scope> {
    let lowered = name.to_ascii_lowercase();
    LITERAL_SCOPES
        .iter()
        .find(|(keyword, _)| *keyword == lowered)
        .map(|(_, scope)| Scope::known(*scope))
}
/// Keys whose block is a localisation-command payload, not script.
///
/// `custom_override_tooltip = { tooltip = { localization_key = X NUM_DIVISIONS = 0 STATE = [447.GetName] } }`
/// contains loc placeholders that are not effects/triggers; their block runs as data.
const LOCALISATION_COMMAND_BLOCKS: &[&str] = &[
    "tooltip",
    "custom_override_tooltip",
    "custom_effect_tooltip",
    "custom_trigger_tooltip",
    "effect_tooltip",
    "trigger_tooltip",
];

/// True for a localisation-command payload block.
#[must_use]
pub fn is_localisation_command_block(key: &str) -> bool {
    LOCALISATION_COMMAND_BLOCKS
        .iter()
        .any(|candidate| candidate.eq_ignore_ascii_case(key))
}
