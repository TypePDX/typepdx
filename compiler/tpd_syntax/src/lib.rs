//! Lossless syntax layer for Hearts of Iron IV PDX script and CWTools config.
//!
//! The layer owns the whole byte-level contract of TypePDX:
//!
//! - [`lexer`] splits decoded text into tokens while keeping every byte;
//! - [`parser`] builds a rowan concrete syntax tree with error recovery, for both PDX
//!   script and `.cwt` config;
//! - [`ast`] is a typed facade over the CST for later stages;
//! - [`print`] reproduces the input bytes exactly;
//! - [`format`] renders a canonical form independent of the input layout;
//! - [`visitor`] walks the tree without exposing rowan details.
//!
//! Invariants: [`parser::Parse::to_bytes`] equals the input for every byte sequence, and
//! parsing arbitrary bytes terminates without panicking.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod ast;
mod debug;
mod error;
mod format;
mod lexer;
mod parser;
mod print;
mod syntax_kind;
mod visitor;

pub use ast::{AstNode, Block, SourceFile, Statement, Value};
pub use debug::debug_tree;
pub use error::{SyntaxError, SyntaxErrorKind};
pub use format::{FormatStyle, Formatter, format_source};
pub use lexer::{LexMode, Lexed, Token, lex};
pub use parser::{Parse, parse_cwt, parse_pdx};
pub use print::print_verbatim;
pub use syntax_kind::{Lang, SyntaxElement, SyntaxKind, SyntaxNode, SyntaxToken};
pub use tpd_span::{Encoding, SourceText};
pub use visitor::{Visitor, walk};
