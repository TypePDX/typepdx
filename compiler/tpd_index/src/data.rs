//! Extraction rules and generated symbol-table names that are not derivable from CWTools.
//!
//! Some content types declare definitions as `key = { ... }` without a `name_field`. For
//! those types an atom statement with the same shape (for example `designer = yes` inside
//! an ideas category) is a property, not a definition. This table lists the block-content
//! types where atom definitions must be ignored. It stays here until CWTools exposes the
//! distinction itself.

/// Types whose definitions are always blocks.
pub(crate) const BLOCK_CONTENT_TYPES: &[&str] = &[
    "idea",
    "focus",
    "shared_focus",
    "focus_tree",
    "character",
    "decision",
    "technology",
    "state",
    "building",
    "dynamic_modifier",
    "oob",
    "game_rule",
];

/// `type_per_file` types whose definition name is the file stem.
///
/// `history/units/*.txt` files are OOB definitions named by their file (`AFA_1936.txt` is the
/// `AFA_1936` OOB); the file body contains structural blocks (`division_template`, `units`,
/// ...) that are not definitions. Other `type_per_file` types (`country_tag_file`,
/// `country_file`, ...) still name their definitions with top-level keys, so they keep the
/// key-based extraction.
pub(crate) const FILE_STEM_TYPES: &[&str] = &["oob"];

/// Symbol table for declared event namespaces (`add_namespace`).
pub(crate) const EVENT_NAMESPACE_TYPE: &str = "event_namespace";

/// Symbol table for advisor `idea_token` values.
pub(crate) const ADVISOR_IDEA_TYPE: &str = "advisor_idea";

/// Symbol table for English localisation keys.
pub(crate) const LOCALISATION_TYPE: &str = "localisation";

/// Symbol table for GFX sprite names.
pub(crate) const GFX_TYPE: &str = "gfx";
