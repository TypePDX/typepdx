//! Loading CWTools config trees into one database.

use std::borrow::Cow;
use std::path::{Path, PathBuf};

use tpd_span::Name;
use tpd_syntax::{Parse, SyntaxError, parse_cwt};
use walkdir::WalkDir;

use super::entry::{CwtEntry, CwtEntryKind, build_entries};
use crate::error::ConfigError;

/// Summary of one loaded `.cwt` file.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct CwtFileInfo {
    /// Root-relative path with forward slashes.
    pub path: Name,
    /// Number of top-level entries.
    pub entries: usize,
    /// Number of syntax errors (always zero for a successfully loaded database).
    pub syntax_errors: usize,
}

/// A whole CWTools config tree loaded into memory.
#[derive(Debug, Clone, Default, Eq, PartialEq)]
pub struct CwtDatabase {
    /// Loaded files in load order.
    pub files: Vec<CwtFileInfo>,
    /// All entries across all files, in file order.
    pub entries: Vec<CwtEntry>,
}

impl CwtDatabase {
    /// Loads every `.cwt` file below `root`, sorted by root-relative path.
    ///
    /// # Errors
    ///
    /// Fails when a file cannot be read or any file contains syntax errors.
    pub fn load_dir(root: &Path) -> Result<Self, ConfigError> {
        if !root.is_dir() {
            return Err(ConfigError::Io {
                path: root.to_path_buf(),
                source: std::io::Error::from(std::io::ErrorKind::NotFound),
            });
        }
        let mut paths: Vec<PathBuf> = WalkDir::new(root)
            .follow_links(false)
            .into_iter()
            .filter_map(Result::ok)
            .filter(|entry| {
                entry.file_type().is_file()
                    && entry.path().extension().and_then(|ext| ext.to_str()) == Some("cwt")
            })
            .map(walkdir::DirEntry::into_path)
            .collect();
        paths.sort();
        let sources = paths
            .into_iter()
            .map(|path| {
                let relative = path.strip_prefix(root).unwrap_or(&path);
                let name = Name::new(relative.to_string_lossy().replace('\\', "/"));
                (name, path)
            })
            .collect();
        Self::load_named(sources)
    }

    /// Loads an explicit list of `.cwt` files in the given order.
    ///
    /// Source locations use the file name (not a root-relative path).
    ///
    /// # Errors
    ///
    /// Fails when a file cannot be read or any file contains syntax errors.
    pub fn load_files(paths: impl IntoIterator<Item = PathBuf>) -> Result<Self, ConfigError> {
        let sources = paths
            .into_iter()
            .map(|path| {
                let name = path.file_name().and_then(|name| name.to_str()).map_or_else(
                    || Name::new(path.to_string_lossy().replace('\\', "/")),
                    Name::new,
                );
                (name, path)
            })
            .collect();
        Self::load_named(sources)
    }

    /// Builds a database from in-memory sources, preserving the given order.
    ///
    /// # Errors
    ///
    /// Fails when any source contains syntax errors.
    pub fn from_sources(sources: &[(Name, &[u8])]) -> Result<Self, ConfigError> {
        let mut database = Self::default();
        let mut failures = Vec::new();
        for (name, bytes) in sources {
            if !push_file(&mut database, name.clone(), bytes) {
                failures.push(name.clone());
            }
        }
        finish_or_error(database, failures)
    }

    fn load_named(sources: Vec<(Name, PathBuf)>) -> Result<Self, ConfigError> {
        let mut database = Self::default();
        let mut failures = Vec::new();
        for (name, path) in sources {
            let bytes = std::fs::read(&path).map_err(|source| ConfigError::Io { path, source })?;
            if !push_file(&mut database, name.clone(), &bytes) {
                failures.push(name);
            }
        }
        finish_or_error(database, failures)
    }

    /// Entries of one kind.
    pub fn entries_of_kind(&self, kind: CwtEntryKind) -> impl Iterator<Item = &CwtEntry> {
        self.entries.iter().filter(move |entry| entry.kind == kind)
    }

    /// Total number of entries.
    #[must_use]
    pub fn entry_count(&self) -> usize {
        self.entries.len()
    }
}

fn finish_or_error(database: CwtDatabase, failures: Vec<Name>) -> Result<CwtDatabase, ConfigError> {
    if let Some(first) = failures.first() {
        return Err(ConfigError::SyntaxErrors {
            count: failures.len(),
            first: first.clone(),
        });
    }
    Ok(database)
}

/// Parses one file and appends its entries; returns false when it had syntax errors.
fn push_file(database: &mut CwtDatabase, name: Name, bytes: &[u8]) -> bool {
    let normalized = normalize_line_endings(bytes);
    let parse = parse_cwt(&normalized);
    let syntax_errors = parse.errors().len();
    let entries = build_entries(&parse.syntax(), &name);
    database.files.push(CwtFileInfo {
        path: name,
        entries: entries.len(),
        syntax_errors,
    });
    database.entries.extend(entries);
    syntax_errors == 0
}

/// Normalizes CRLF to LF before parsing.
///
/// Byte spans of CWT entries end up in the generated schema, so a checkout with CRLF line
/// endings (Windows `autocrlf`) would otherwise produce different spans and schema digests
/// than a LF checkout. Normalizing the source keeps generation byte-identical on every
/// platform; the parser only needs the semantic text.
fn normalize_line_endings(bytes: &[u8]) -> Cow<'_, [u8]> {
    if !bytes.windows(2).any(|window| window == b"\r\n") {
        return Cow::Borrowed(bytes);
    }
    let mut normalized = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'\r' && bytes.get(index + 1) == Some(&b'\n') {
            index += 1;
            continue;
        }
        normalized.push(bytes[index]);
        index += 1;
    }
    Cow::Owned(normalized)
}

/// A single parsed `.cwt` file, kept for the `cwt` inspection command.
#[derive(Debug, Clone)]
pub struct CwtFile {
    parse: Parse,
}

impl CwtFile {
    /// Parses CWT bytes.
    #[must_use]
    pub fn parse(bytes: &[u8]) -> Self {
        let normalized = normalize_line_endings(bytes);
        Self {
            parse: parse_cwt(&normalized),
        }
    }

    /// The underlying syntax parse (errors, encoding, CST).
    #[must_use]
    pub fn parse_result(&self) -> &Parse {
        &self.parse
    }

    /// Syntax errors found while parsing.
    #[must_use]
    pub fn errors(&self) -> &[SyntaxError] {
        self.parse.errors()
    }

    /// True when the file parsed without syntax errors.
    #[must_use]
    pub fn ok(&self) -> bool {
        self.parse.ok()
    }

    /// Semantic entries, located in `file` (root-relative).
    #[must_use]
    pub fn entries(&self, file: Name) -> Vec<CwtEntry> {
        build_entries(&self.parse.syntax(), &file)
    }

    /// Number of entries of each kind.
    #[must_use]
    pub fn count_by_kind(&self, file: Name) -> std::collections::BTreeMap<CwtEntryKind, usize> {
        let mut counts = std::collections::BTreeMap::new();
        for entry in self.entries(file) {
            *counts.entry(entry.kind).or_insert(0) += 1;
        }
        counts
    }
}
