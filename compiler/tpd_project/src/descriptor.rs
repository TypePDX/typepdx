//! Parsing of `descriptor.mod` / `*.mod` files.
//!
//! Descriptors are ordinary PDX script. Parsing reuses the lossless syntax layer and keeps
//! only the fields the project model needs; unknown fields are ignored on purpose, because
//! descriptors belong to the launcher, not to TypePDX.

use std::path::{Path, PathBuf};

use thiserror::Error;
use tpd_span::Name;
use tpd_syntax::{AstNode, SourceFile, Statement, Value, parse_pdx};

/// Parsed mod descriptor (workshop `descriptor.mod` or launcher `*.mod` file).
#[derive(Debug, Clone, Default, Eq, PartialEq)]
pub struct ModDescriptor {
    /// Display name.
    pub name: Name,
    /// Explicit path from `path="..."`, when present.
    pub path: Option<PathBuf>,
    /// Mod version string.
    pub version: Option<Name>,
    /// Supported game version range.
    pub supported_version: Option<Name>,
    /// Steam workshop id (`remote_file_id`).
    pub remote_file_id: Option<Name>,
    /// Declared dependencies (display names; load-order hints only).
    pub dependencies: Vec<Name>,
    /// Directories this mod replaces wholesale (`replace_path`).
    pub replace_paths: Vec<Name>,
    /// Launcher tags.
    pub tags: Vec<Name>,
    /// Descriptor file this was loaded from.
    pub source: PathBuf,
}

impl ModDescriptor {
    /// Parses descriptor bytes. `source` is recorded for diagnostics.
    ///
    /// # Errors
    ///
    /// Fails when the file has syntax errors or no statements.
    pub fn parse(bytes: &[u8], source: &Path) -> Result<Self, DescriptorError> {
        let parse = parse_pdx(bytes);
        if let Some(error) = parse.errors().first() {
            return Err(DescriptorError::Syntax {
                path: source.to_path_buf(),
                message: error.kind.to_string(),
            });
        }
        let Some(file) = SourceFile::cast(parse.syntax()) else {
            return Err(DescriptorError::Empty {
                path: source.to_path_buf(),
            });
        };

        let mut descriptor = Self {
            source: source.to_path_buf(),
            ..Self::default()
        };
        for statement in file.statements() {
            let Some(key) = statement.key_token() else {
                continue;
            };
            match key.text() {
                "name" => {
                    if let Some(name) = scalar(&statement) {
                        descriptor.name = name;
                    }
                }
                "path" => {
                    descriptor.path = scalar(&statement).map(|name| PathBuf::from(name.as_str()))
                }
                "version" => descriptor.version = scalar(&statement),
                "supported_version" => descriptor.supported_version = scalar(&statement),
                "remote_file_id" => descriptor.remote_file_id = scalar(&statement),
                "replace_path" => {
                    if let Some(path) = scalar(&statement) {
                        descriptor.replace_paths.push(path);
                    }
                }
                "dependencies" => descriptor.dependencies = list(&statement),
                "tags" => descriptor.tags = list(&statement),
                _ => {}
            }
        }

        if descriptor.name.is_empty()
            && let Some(stem) = source.file_stem().and_then(|stem| stem.to_str())
        {
            descriptor.name = Name::new(stem);
        }
        Ok(descriptor)
    }

    /// Reads and parses a descriptor file.
    ///
    /// # Errors
    ///
    /// Fails on I/O or syntax errors.
    pub fn from_file(path: &Path) -> Result<Self, DescriptorError> {
        let bytes = std::fs::read(path).map_err(|source| DescriptorError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        Self::parse(&bytes, path)
    }
}

/// Errors while loading a mod descriptor.
#[derive(Debug, Error)]
pub enum DescriptorError {
    /// Descriptor could not be read.
    #[error("cannot read descriptor `{}`: {source}", path.display())]
    Io {
        /// Descriptor path.
        path: PathBuf,
        /// Underlying I/O error.
        #[source]
        source: std::io::Error,
    },
    /// Descriptor contains syntax errors.
    #[error("invalid descriptor `{}`: {message}", path.display())]
    Syntax {
        /// Descriptor path.
        path: PathBuf,
        /// First syntax error message.
        message: String,
    },
    /// Descriptor contains no statements.
    #[error("descriptor `{}` is empty", path.display())]
    Empty {
        /// Descriptor path.
        path: PathBuf,
    },
}

fn scalar(statement: &Statement) -> Option<Name> {
    let value = statement.value()?;
    let text = clean(&value.text());
    (!text.is_empty()).then(|| Name::new(text))
}

fn list(statement: &Statement) -> Vec<Name> {
    statement
        .block()
        .map(|block| {
            block
                .elements()
                .filter_map(Value::cast)
                .map(|value| clean(&value.text()))
                .filter(|value| !value.is_empty())
                .map(Name::new)
                .collect()
        })
        .unwrap_or_default()
}

/// Trims and removes one pair of surrounding double quotes.
fn clean(raw: &str) -> String {
    let trimmed = raw.trim();
    let unquoted = trimmed
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or(trimmed);
    unquoted.trim().to_owned()
}
