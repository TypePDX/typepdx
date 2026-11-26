//! Name matching helpers for "did you mean" suggestions.
//!
//! The edit-distance algorithm lives in [`tpd_diag::suggest`]; this module only knows which
//! candidate sets a check searches.

use tpd_config::Schema;
use tpd_index::ContentDb;
use tpd_span::Name;

/// Nearest schema effect/trigger within the shared edit-distance bound.
pub(crate) fn nearest_schema_name(schema: &Schema, name: &str) -> Option<Name> {
    tpd_diag::suggest::nearest_name(
        schema
            .effects
            .keys()
            .chain(schema.triggers.keys())
            .map(Name::as_str),
        name,
    )
}

/// Case-insensitive project symbol matching `name` exactly ignoring case.
pub(crate) fn project_symbol_suggestion(index: &ContentDb, name: &str) -> Option<(Name, Name)> {
    for (type_name, definitions) in &index.symbols {
        for candidate in definitions.keys() {
            if candidate.as_str() != name
                && candidate.as_str().eq_ignore_ascii_case(name)
                && candidate.chars().any(char::is_uppercase)
            {
                return Some((type_name.clone(), candidate.clone()));
            }
        }
    }
    None
}
