//! Content index: definitions extracted from a project, plus symbol tables.
//!
//! Extraction is driven by the schema's `type[...]` definitions and by a small set of
//! explicit extractors for non-schema content:
//!
//! - the [schema extractor](extractors::SchemaExtractor) scans files selected by each type's
//!   `path`, `path_file`, `path_extension`, `path_strict` and `skip_root_key` rules and
//!   records definitions named by `name_field` (or the block key when there is none);
//! - [localisation](extractors::LocalisationExtractor): English keys;
//! - [gfx](extractors::GfxExtractor): `spriteType` names;
//! - [complex enums](ComplexEnumExtractor): values located by each schema complex enum's
//!   `path` and `name` rule;
//! - event namespaces (`add_namespace`) and advisor idea tokens are collected by the schema
//!   extractor because they live in ordinary script files.
//!
//! The database stores [`Name`](tpd_span::Name) identifiers and [`Span`](tpd_span::Span)
//! locations, so index entries clone pointers instead of strings.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod complex_enums;
mod data;
mod db;
mod error;
mod extract;
mod extractors;
mod indexer;

pub use complex_enums::ComplexEnumExtractor;
pub use db::{ContentDb, ContentStats, Duplicate, IndexWork, SymbolLoc};
pub use error::IndexError;
pub use extract::{ExtractContext, Extractor};
pub use extractors::{GfxExtractor, LocalisationExtractor, SchemaExtractor};
pub use indexer::{Indexer, build, build_from_files, supports_type};
