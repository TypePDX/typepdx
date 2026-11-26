//! Code generators: game rules, on_actions, localisation, gfx and state deltas.
//!
//! A [`CodegenSpec`] is a JSON feature declaration. Each generator turns a subset of it into
//! overlay files through the [`crate::ir`] renderer; state deltas patch the resolved vanilla
//! state file and emit a modified copy at the same relative path (mod overlay semantics).

mod generators;
mod spec;
mod write;

pub use generators::generators;
pub use spec::{
    CodegenSpec, EffectSpec, GameRuleOption, GameRuleSpec, GfxSprite, LocEntry, OnActionCase,
    OnActionSpec, StateDelta,
};
pub use write::{
    CodegenReport, GeneratedFile, Generator, atom_text, generate_all, generate_selected,
    write_generated,
};
