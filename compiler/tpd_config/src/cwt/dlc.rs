//! DLC requirements implied by CWTools split files.
//!
//! CWTools stores post-release content in per-DLC files (`effects_nsb.cwt`, ...). The
//! suffix-to-DLC mapping is game data: keep it in one table so schema generation and future
//! checks cannot drift apart.

/// DLC split-file suffixes and the DLC they belong to.
const SPLIT_FILES: &[(&str, &str)] = &[
    ("_aat", "Arms Against Tyranny"),
    ("_bba", "By Blood Alone"),
    ("_gtd", "Gotterdammerung"),
    ("_nsb", "No Step Back"),
    ("_toa", "Thunder at Our Gates"),
];

/// DLC required by a CWT file, based on its split-file suffix.
#[must_use]
pub fn dlc_for_file(file: &str) -> Option<&'static str> {
    let file_name = file.rsplit('/').next().unwrap_or(file);
    let stem = file_name.strip_suffix(".cwt").unwrap_or(file_name);
    SPLIT_FILES
        .iter()
        .find(|(suffix, _)| stem.ends_with(suffix))
        .map(|(_, dlc)| *dlc)
}
