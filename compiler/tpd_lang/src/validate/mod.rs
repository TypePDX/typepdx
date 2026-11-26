//! Compile-time validation of typed declarations.

mod definitions;
mod fields;
mod game_rules;
mod localisation;
mod selectors;

pub(crate) use definitions::validate_definitions;
pub(crate) use fields::validate_fields;
pub(crate) use game_rules::validate_game_rules;
pub(crate) use localisation::validate_loc_duplicates;
pub(crate) use selectors::validate_selectors;
