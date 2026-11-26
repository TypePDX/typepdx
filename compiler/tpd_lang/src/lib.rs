//! TypePDX language front-end.
//!
//! The crate parses the typed `.tpd` surface syntax into declarations; the compiler that
//! validates, resolves references and renders PDX files lives in the `compile` module.
//!
//! The language is intentionally small: typed declarations wrap arbitrary PDX bodies, while
//! variants, slices, copies, typed references and `extend` patches add structure that plain
//! script cannot express safely.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

pub mod ast;
mod body;
pub mod compile;
mod extend;
pub mod lex;
pub mod parser;
mod render;
mod validate;

pub use ast::{
    Body, CharacterDef, CopyDef, CountryHistoryDef, DecisionCategoryDef, DecisionDef, EventDef,
    Extend, ExtendOp, FocusDef, FocusTree, GameRule, GameRuleOption, GfxDecl, Guard, Idea, Item,
    LocDef, RawItem, TechnologyDef, TpdFile, Variant, VariantCase, VariantKind,
};
pub use compile::{CompileError, CompileOptions, CompileOutput, GeneratedFile, compile};
pub use lex::{LexError, Token, TokenKind, lex};
pub use parser::{ParseError, parse_tpd};
pub use tpd_diag::{Code, Diagnostic};
