//! Declarative patch/merge/extend operations for PDX script files.
//!
//! A patch targets files by glob, addresses a statement by key path (plus an optional `id`
//! discriminator) and applies one operation:
//!
//! - `merge`: add child statements that do not exist yet;
//! - `extend`: append child statements unconditionally;
//! - `replace`: replace the statement value;
//! - `remove`: delete the statement.
//!
//! Patches are applied in memory over the overlay-resolved project, validated by
//! re-parsing and written to an output directory; game and mod files are never modified in
//! place.

mod apply;
mod engine;
mod spec;

pub use apply::{apply_patch_to_text, apply_patches};
pub use engine::glob_match;
pub use spec::{Patch, PatchAction, PatchOp, PatchOptions, PatchReport, PatchSpec, PatchStatus};
