//! Extracted symbols, duplicates and statistics.

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use tpd_span::{FileSpan, Name};

/// Location of one definition occurrence.
#[derive(Debug, Clone, Eq, PartialEq, Serialize, Deserialize)]
pub struct SymbolLoc {
    /// File and byte range of the occurrence.
    pub site: FileSpan,
}

/// Two or more definitions sharing the same type and name.
#[derive(Debug, Clone, Eq, PartialEq, Serialize, Deserialize)]
pub struct Duplicate {
    /// Definition type (`focus`, `idea`, ...).
    pub type_name: Name,
    /// Definition name.
    pub name: Name,
    /// First seen location.
    pub first: SymbolLoc,
    /// Additional location.
    pub duplicate: SymbolLoc,
}

/// Work performed by one indexing pass, for run statistics.
#[derive(Debug, Clone, Copy, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct IndexWork {
    /// Files that matched at least one extractor.
    pub files: usize,
    /// Files read from disk.
    pub reads: usize,
    /// Files parsed.
    pub parses: usize,
    /// Files whose parse reported syntax errors.
    pub syntax_error_files: usize,
    /// Bytes read from disk.
    pub bytes: usize,
}

impl IndexWork {
    /// Adds another fragment of work.
    pub fn merge(&mut self, other: Self) {
        self.files = self.files.saturating_add(other.files);
        self.reads = self.reads.saturating_add(other.reads);
        self.parses = self.parses.saturating_add(other.parses);
        self.syntax_error_files = self
            .syntax_error_files
            .saturating_add(other.syntax_error_files);
        self.bytes = self.bytes.saturating_add(other.bytes);
    }
}

/// Extraction statistics.
#[derive(Debug, Clone, Copy, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct ContentStats {
    /// Files parsed by the indexer (once per file, however many extractors matched it).
    pub files_parsed: usize,
    /// Files that parsed with syntax errors.
    pub files_with_syntax_errors: usize,
    /// Total definition occurrences.
    pub definitions: usize,
    /// Types that produced at least one definition.
    pub types_with_definitions: usize,
}

/// Extracted content database.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ContentDb {
    /// Type name to definition name to locations.
    pub symbols: IndexMap<Name, IndexMap<Name, Vec<SymbolLoc>>>,
    /// Duplicate definitions for unique types.
    pub duplicates: Vec<Duplicate>,
    /// Extraction statistics.
    pub stats: ContentStats,
    /// Localisation keys by language (all languages, not just English).
    pub localisation_languages: IndexMap<Name, std::collections::BTreeSet<Name>>,
    /// Representative source location per localisation language.
    pub localisation_files: IndexMap<Name, SymbolLoc>,
    /// Every localisation key occurrence across all languages (for rename plans).
    pub localisation_locations: IndexMap<Name, Vec<SymbolLoc>>,
    /// Complex enum name to the values extracted from the files the schema definition
    /// points at. Enums whose definition carries no usable `path`/`name` rule are absent.
    #[serde(default)]
    pub complex_enum_values: IndexMap<Name, std::collections::BTreeSet<Name>>,
}

impl ContentDb {
    /// Definitions of one type.
    #[must_use]
    pub fn symbols_of(&self, type_name: &str) -> Option<&IndexMap<Name, Vec<SymbolLoc>>> {
        self.symbols.get(type_name)
    }

    /// Number of unique names for a type.
    #[must_use]
    pub fn count(&self, type_name: &str) -> usize {
        self.symbols_of(type_name).map_or(0, IndexMap::len)
    }

    /// True when a type has a definition with the given name.
    #[must_use]
    pub fn contains(&self, type_name: &str, name: &str) -> bool {
        self.symbols_of(type_name)
            .is_some_and(|definitions| definitions.contains_key(name))
    }

    /// Total definition occurrences.
    #[must_use]
    pub fn total_definitions(&self) -> usize {
        self.stats.definitions
    }

    /// `(type, unique count)` pairs sorted by descending count, then by name.
    #[must_use]
    pub fn type_counts(&self) -> Vec<(&str, usize)> {
        let mut counts: Vec<(&str, usize)> = self
            .symbols
            .iter()
            .map(|(type_name, definitions)| (type_name.as_str(), definitions.len()))
            .collect();
        counts.sort_by(|left, right| right.1.cmp(&left.1).then_with(|| left.0.cmp(right.0)));
        counts
    }

    /// Records one definition, reporting a duplicate when the type requires uniqueness.
    pub(crate) fn record(
        &mut self,
        type_name: &Name,
        name: Name,
        location: SymbolLoc,
        unique: bool,
    ) {
        let definitions = self.symbols.entry(type_name.clone()).or_default();
        if let Some(existing) = definitions.get_mut(&name) {
            if unique && let Some(first) = existing.first() {
                self.duplicates.push(Duplicate {
                    type_name: type_name.clone(),
                    name: name.clone(),
                    first: first.clone(),
                    duplicate: location.clone(),
                });
            }
            existing.push(location);
        } else {
            definitions.insert(name, vec![location]);
        }
    }

    /// Computes the derived statistics after extraction.
    pub(crate) fn finish_stats(&mut self) {
        self.stats.definitions = self
            .symbols
            .values()
            .flat_map(|definitions| definitions.values())
            .map(Vec::len)
            .sum();
        self.stats.types_with_definitions = self
            .symbols
            .values()
            .filter(|definitions| !definitions.is_empty())
            .count();
    }
}
