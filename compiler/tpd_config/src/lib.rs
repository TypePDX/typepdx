//! CWTools configuration model and generated schema tables.
//!
//! The crate has two layers:
//!
//! - [`cwt`] parses the pinned CWTools `Config/` tree into a semantic model of entries,
//!   annotations and generic rule bodies; it has no knowledge of the schema tables.
//! - [`schema`] turns that model into deterministic effect/trigger/modifier/scope/type
//!   tables with a digest, and serialises them for the CLI.
//!
//! Schema generation never reads files: the database stores root-relative source names, so
//! output is machine-independent and reproducible.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod error;

pub mod cwt;
pub mod schema;

pub use cwt::{
    Annotations, CwtBlock, CwtDatabase, CwtEntry, CwtEntryKind, CwtField, CwtFile, CwtFileInfo,
    CwtItem, CwtValue, ScopeOverrides, bracket_parts, dlc_for_file,
};
pub use error::ConfigError;
pub use schema::{
    AtomRule, Cardinality, ComplexEnumDef, EffectOverload, FieldScope, LinkDef, ModifierDef,
    Provenance, RuleBlock, RuleField, RuleShape, Schema, SchemaIndex, SchemaStats, SchemaSummary,
    ScopeDef, ScopeId, ScopeSet, Severity, SourceLoc, TriggerOverload, TypeDef, TypeSubtype,
    WellKnown, generate, is_wildcard_key, wildcard_key_matches,
};
