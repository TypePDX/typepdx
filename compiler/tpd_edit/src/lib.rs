//! Editing layer: patch engine, PDX document IR and code generators.
//!
//! - [`patch`] applies declarative merge/extend/replace/remove operations over the
//!   overlay-resolved project without touching game or mod files;
//! - [`ir`] is the structured document model and canonical renderer used by generators;
//! - [`codegen`] generates game rules, on_actions, localisation, gfx and state overlays
//!   from a JSON spec.
//!
//! All operations are offline: they read the project, build output in memory, validate it
//! by re-parsing, and write only into a caller-provided output directory.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

pub mod codegen;
pub mod ir;
pub mod patch;
pub mod rename;

mod error;

pub use codegen::{
    CodegenReport, CodegenSpec, EffectSpec, GameRuleOption, GameRuleSpec, GeneratedFile, Generator,
    GfxSprite, LocEntry, OnActionCase, OnActionSpec, StateDelta, generate_all, generate_selected,
    generators, write_generated,
};
pub use error::EditError;
pub use ir::{PdxBlock, PdxDocument, PdxItem, PdxValue, quote_atom};
pub use patch::{
    Patch, PatchAction, PatchOp, PatchOptions, PatchReport, PatchSpec, PatchStatus,
    apply_patch_to_text, apply_patches, glob_match,
};
pub use rename::{RenameEdit, RenameKind, RenamePlan, RenameRole, apply_rename, plan_rename};
