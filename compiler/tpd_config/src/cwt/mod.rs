//! Semantic model of CWTools configuration files.
//!
//! The syntax tree comes from [`tpd_syntax::parse_cwt`]; this module adds the CWTools
//! meaning on top: bracketed top-level entries (`alias[effect:add_ideas]`, `type[focus]`,
//! ...), `##` options and `###` documentation attached to entries and fields, and a generic
//! value tree used by the schema generator.
//!
//! All identifiers and source names are [`Name`](tpd_span::Name) values, so cloning an
//! entry or a table key shares memory instead of copying text.

mod annotations;
mod database;
mod dlc;
mod entry;
mod value;

pub use annotations::{Annotations, ScopeOverrides};
pub use database::{CwtDatabase, CwtFile, CwtFileInfo};
pub use dlc::dlc_for_file;
pub use entry::{CwtEntry, CwtEntryKind, bracket_parts};
pub use value::{CwtBlock, CwtField, CwtItem, CwtValue};

/// Strips surrounding double quotes from a CWT atom and trims it.
#[must_use]
pub fn unquote(text: &str) -> &str {
    let trimmed = text.trim();
    if trimmed.len() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"') {
        &trimmed[1..trimmed.len() - 1]
    } else {
        trimmed
    }
}
