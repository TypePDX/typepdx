//! Context-aware typed HIR lowering for PDX script.
//!
//! PDX script is context-sensitive: the same `key = { ... }` shape can be a trigger, an
//! effect, a list of data fields or a nested scope. The lowerer performs the classification
//! the resolver and checker need:
//!
//! - **context**: [`Context::Data`], [`Context::Trigger`] or [`Context::Effect`];
//! - **call kind**: schema effect/trigger, scripted effect/trigger, or unknown;
//! - **scope**: the statically known scope (`every_state = { ... }` pushes `state`) or
//!   [`Scope::Unknown`], with the chain of enclosing scopes recorded so `PREV`/`ROOT`/`FROM`
//!   blocks resolve against the scope they refer to instead of the current one.
//!
//! The lowered tree is flat: one [`HirArena`] owns every node and children/parents are
//! [`HirId`] handles. Lowering captures everything later passes need once — spans, the
//! typed operator, the cleaned atom and its quoted flag, the focus context, block argument
//! roles — so the syntax tree is dropped after lowering and no HIR type retains it. Keys are
//! shared [`Name`](tpd_span::Name) values; atoms are cleaned [`Name`] values.
//!
//! Heuristic tables (scope keywords, trigger/effect field names, weight containers, literal
//! scopes) live in [`keywords`] as named data with tests.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod context;
mod hir;
mod id;
pub mod keywords;
mod lower;
mod text;

pub use context::{CallKind, Context, Scope};
pub use hir::{
    AtomValue, HirArena, HirBlock, HirChildren, HirFile, HirNode, HirStatement, HirValue, Operator,
};
pub use id::HirId;
pub use keywords::{is_scope_keyword, scope_for_block_key};
pub use lower::{Lowerer, ScopeShape};
pub use text::clean_atom;
