//! Tables that encode PDX script knowledge used by resolution.
//!
//! These lists are heuristic by nature: the engine knows flag functions, localisation fields
//! and argument reference families by position. Keeping them in one module makes the
//! heuristics reviewable and testable instead of scattering literal comparisons.

use crate::FlagKind;

/// Keys that are data/parameters even inside effect or trigger blocks.
pub(crate) const DATA_KEYS: &[&str] = &[
    "chance",
    "log",
    "seed",
    "tooltip",
    "text",
    "name",
    "factor",
    "dig_in_factor",
    "include_invisible",
    "add",
    "multiply",
    "remove",
    "id",
    "value",
    "amount",
    "days",
    "months",
    "years",
    "hours",
    "duration",
    "priority",
    "icon",
    "picture",
    "target",
    "country",
    "state",
    "tag",
    "type",
    "level",
    "province",
    "owner",
    "controller",
    "limit",
    "trigger",
    "effect",
    "modifier",
    "scope",
    "position",
    "x",
    "y",
    "random",
    "random_hours",
    "random_days",
    "date",
    "division",
    "division_template",
    "oob",
    "template",
    "count",
    "size",
    "compare",
    "var",
    "index",
    "array",
    "break",
    "start",
    "end",
    "set",
    "base",
    "ai_chance",
    "token",
    "bonus",
    "production_bonus",
    "equipment_bonus",
    "special_trait_background",
    "localization_key",
    "desc",
    "regiments",
    "is_locked",
    "division_names_group",
    "iteration_output",
    "support_to_remove",
    "my_points_lead",
    "support",
    "prioritize",
    "available",
    "visible",
    "random_select_amount",
    "display_individual_scopes",
    "visible_when_empty",
    "allow_achievements",
    "required_dlc",
    "less_than",
    "greater_than",
    "keep_completed",
    "copy_completed_from",
    "rule",
    "option",
    "tooltip_key",
];

/// Flag functions: script key, flag kind and whether it writes or reads.
pub(crate) const FLAG_FUNCTIONS: &[(&str, FlagKind, bool)] = &[
    ("set_country_flag", FlagKind::Country, true),
    ("has_country_flag", FlagKind::Country, false),
    ("set_global_flag", FlagKind::Global, true),
    ("has_global_flag", FlagKind::Global, false),
    ("set_state_flag", FlagKind::State, true),
    ("has_state_flag", FlagKind::State, false),
    ("set_character_flag", FlagKind::Character, true),
    ("has_character_flag", FlagKind::Character, false),
    ("set_unit_leader_flag", FlagKind::UnitLeader, true),
    ("has_unit_leader_flag", FlagKind::UnitLeader, false),
];

/// Flag function classification.
#[must_use]
pub(crate) fn flag_function(key: &str) -> Option<(FlagKind, bool)> {
    FLAG_FUNCTIONS
        .iter()
        .find(|(name, _, _)| *name == key)
        .map(|(_, kind, write)| (*kind, *write))
}

/// Content types accepted by `<type>` argument rules.
pub(crate) const REF_TYPE_FAMILIES: &[&str] = &[
    "event",
    "focus",
    "shared_focus",
    "idea",
    "state",
    "character",
    "focus_tree",
    "dynamic_modifier",
    "technology",
    "game_rule",
    "decision",
    "oob",
    "ideology",
    "terrain",
    "strategic_region",
    "building",
    "unit",
];

/// Fields that hold localisation keys, depending on the containing directory.
#[must_use]
pub(crate) fn is_localisation_field(field: &str, path: &str) -> bool {
    match field {
        "title" | "desc" => {
            path.starts_with("events/")
                || path.starts_with("common/decisions/")
                || path.starts_with("common/ideas/")
        }
        "name" => {
            path.starts_with("events/")
                || path.starts_with("common/characters/")
                || path.starts_with("common/ideas/")
                || path.starts_with("common/decisions/")
        }
        "tooltip"
        | "effect_tooltip"
        | "trigger_tooltip"
        | "custom_effect_tooltip"
        | "custom_trigger_tooltip"
        | "custom_tooltip"
        | "loc_key" => true,
        "text" => path.starts_with("common/game_rules/"),
        _ => false,
    }
}

/// Fields that hold `GFX_` sprite names.
#[must_use]
pub(crate) fn is_gfx_field(field: &str) -> bool {
    matches!(
        field,
        "icon" | "picture" | "background" | "portrait" | "small" | "large" | "sprite"
    )
}
