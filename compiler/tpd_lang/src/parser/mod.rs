//! Recursive-descent parser for the TypePDX surface syntax.
//!
//! Typed bodies are captured as raw source text; nested focus definitions inside a
//! `focus_tree` are parsed into typed nodes so the compiler can generate `id = ...` fields
//! and validate focus structure.

mod core;
mod decls;

pub use core::{ParseError, parse_tpd};
