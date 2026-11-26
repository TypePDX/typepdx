//! Compiler driver: collection, variant/slice selection, typed references, rendering.
//!
//! The compiler is pure with respect to the project: it parses one typed source, validates
//! it, renders overlay files into memory and only reads existing files for `extend`
//! patches. Writing artifacts and caching belong to the CLI.

mod collect;
mod references;
mod symbols;
mod variants;

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use thiserror::Error;
use tpd_config::Schema;
use tpd_diag::Diagnostic;
use tpd_index::ContentDb;
use tpd_project::Project;
use tpd_span::Name;

use crate::ast::{Guard, TpdFile};
use crate::extend;
use crate::render;
use crate::validate;

use collect::collect_item;

pub(crate) use collect::{Collected, CollectedDecision};
pub(crate) use references::{Resolver, copy_reference};
pub(crate) use symbols::Symbols;
pub(crate) use variants::RuntimeSelector;

/// Compile configuration derived from the CLI (`--world`, `--dlc`).
#[derive(Debug, Clone, Default)]
pub struct CompileOptions {
    /// World-dimension assignments used by `slice` declarations.
    pub worlds: BTreeMap<Name, Name>,
    /// Enabled DLCs used by `has_dlc` guards.
    pub dlcs: BTreeSet<Name>,
}

/// One generated output file (path is relative to the build directory).
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct GeneratedFile {
    /// Relative output path.
    pub path: PathBuf,
    /// File contents.
    pub contents: String,
    /// Generator label (`focus`, `idea`, `loc`, `extend`, ...).
    pub kind: Name,
}

impl GeneratedFile {
    /// Creates a generated file.
    #[must_use]
    pub fn new(kind: impl Into<Name>, path: impl Into<PathBuf>, contents: String) -> Self {
        Self {
            path: path.into(),
            contents,
            kind: kind.into(),
        }
    }
}

/// Result of compiling one `.tpd` source.
#[derive(Debug, Clone, Default)]
pub struct CompileOutput {
    /// Module name used for filenames.
    pub module: Name,
    /// Generated files.
    pub files: Vec<GeneratedFile>,
    /// Diagnostics.
    pub diagnostics: Vec<Diagnostic>,
}

impl CompileOutput {
    /// True when any diagnostic is an error.
    #[must_use]
    pub fn has_errors(&self) -> bool {
        self.diagnostics.iter().any(Diagnostic::is_error)
    }
}

/// Failure that prevents the compiler from running.
#[derive(Debug, Error)]
pub enum CompileError {
    /// An `extend` target file could not be read.
    #[error("cannot read extend target `{}`: {source}", path.display())]
    Io {
        /// Absolute path.
        path: PathBuf,
        /// Underlying I/O error.
        #[source]
        source: std::io::Error,
    },
}

/// Compiles one parsed `.tpd` source.
///
/// # Errors
///
/// Fails when an `extend` target file cannot be read; semantic problems are diagnostics.
pub fn compile(
    project: &Project,
    schema: &Schema,
    index: &ContentDb,
    source: &TpdFile,
    source_name: &str,
    options: &CompileOptions,
) -> Result<CompileOutput, CompileError> {
    let path = Name::new(source_name);
    let module = source
        .module
        .clone()
        .unwrap_or_else(|| Name::new("typepdx_generated"));
    let mut diagnostics = Vec::new();
    let mut collected = Collected::default();
    let guards: Vec<Guard> = Vec::new();
    for item in &source.items {
        collect_item(
            item,
            &mut collected,
            options,
            &path,
            &guards,
            &mut diagnostics,
        );
    }
    let symbols = Symbols::from_collected(&collected);

    validate::validate_fields(&collected, index, &symbols, &path, &mut diagnostics);
    validate::validate_definitions(&collected, index, &path, &mut diagnostics);
    validate::validate_selectors(
        &collected.selectors,
        &symbols,
        index,
        &path,
        &mut diagnostics,
    );
    validate::validate_game_rules(&collected.game_rules, index, &path, &mut diagnostics);
    validate::validate_loc_duplicates(&collected.locs, &path, &mut diagnostics);

    let resolver = Resolver::new(index, schema, &symbols, &collected.copies);
    let mut files = render::render_files(&collected, &module, &resolver, &path, &mut diagnostics);
    files.extend(extend::apply_extends(
        project,
        schema,
        index,
        &collected.extends,
        &resolver,
        &path,
        &mut diagnostics,
    )?);
    if !files.is_empty() {
        files.push(render::render_descriptor(&module));
    }
    Ok(CompileOutput {
        module,
        files,
        diagnostics,
    })
}

/// Sanitises a module name for filenames.
#[must_use]
pub(crate) fn sanitize_module(module: &Name) -> String {
    let sanitized: String = module
        .as_str()
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || character == '_' {
                character
            } else {
                '_'
            }
        })
        .collect();
    if sanitized.is_empty() {
        "typepdx_generated".to_owned()
    } else {
        sanitized
    }
}
