//! Heuristic rules used by the checks.
//!
//! These tables describe which references the checker trusts, which targets are dynamic
//! (and therefore unverifiable) and how reference kinds are grouped for ambiguity. Keeping
//! them together makes the checker's conservative choices reviewable. Structural type names
//! come from the schema index; the literals are only fallbacks for schemas that do not
//! declare the entry.

use tpd_config::Schema;
use tpd_hir::is_scope_keyword;
use tpd_resolve::RefKind;
use tpd_span::Name;

/// Files whose scope model depends on schema data we do not model yet.
pub(crate) const ABILITY_PATH_PREFIX: &str = "common/abilities/";

/// Schema key of a well-known structural type.
///
/// Hand-built schemas (tests, embedders) may omit an entry, so the literal the checker used
/// before the schema index existed stays as the fallback; the pinned config declares all of
/// them.
pub(crate) fn well_known_type<'a>(entry: Option<&'a Name>, fallback: &'a str) -> &'a str {
    entry.map_or(fallback, Name::as_str)
}

/// True when definitions extracted for this content type are trusted for existence checks.
pub(crate) fn is_trusted_reference_type(schema: &Schema, type_name: &str) -> bool {
    let well_known = schema.index().well_known();
    [
        well_known_type(well_known.focus.as_ref(), "focus"),
        well_known_type(well_known.shared_focus.as_ref(), "shared_focus"),
        well_known_type(well_known.event.as_ref(), "event"),
        well_known_type(well_known.idea.as_ref(), "idea"),
        well_known_type(well_known.character.as_ref(), "character"),
        well_known_type(well_known.state.as_ref(), "state"),
        well_known_type(well_known.decision.as_ref(), "decision"),
        well_known_type(well_known.dynamic_modifier.as_ref(), "dynamic_modifier"),
        well_known_type(well_known.technology.as_ref(), "technology"),
        well_known_type(well_known.country_tag_file.as_ref(), "country_tag_file"),
        well_known_type(well_known.oob.as_ref(), "oob"),
        well_known_type(well_known.building.as_ref(), "building"),
        well_known_type(well_known.game_rule.as_ref(), "game_rule"),
    ]
    .contains(&type_name)
}

/// True when a reference target cannot be resolved statically.
pub(crate) fn is_dynamic_target(target: &str) -> bool {
    target.starts_with("var:")
        || target.starts_with("temp_var:")
        || target.starts_with("global.")
        || target.starts_with("local.")
        || target.starts_with("event_target:")
        || target.contains('$')
        || target.contains('@')
        || target.contains('[')
        || target.contains(']')
        || is_scope_keyword(target)
}

/// Stable family label used to detect ambiguous targets referenced through several shapes.
///
/// `focus` and `shared_focus` form one family because a reference to either accepts both.
pub(crate) fn ref_family_label<'a>(schema: &'a Schema, kind: &'a RefKind) -> &'a str {
    let well_known = schema.index().well_known();
    let focus = well_known_type(well_known.focus.as_ref(), "focus");
    let shared_focus = well_known_type(well_known.shared_focus.as_ref(), "shared_focus");
    match kind {
        RefKind::Type(type_name)
            if type_name.as_str() == focus || type_name.as_str() == shared_focus =>
        {
            "focus"
        }
        other => other.label(),
    }
}
