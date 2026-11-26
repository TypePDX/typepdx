//! Source text, byte spans, line mapping and shared names.
//!
//! Every other TypePDX crate agrees on these types:
//!
//! - [`Encoding`] and [`SourceText`] decode input bytes and reproduce them exactly;
//! - [`Span`] is a byte range into decoded text;
//! - [`FileId`] and [`FileSpan`] identify a byte range inside one project file without
//!   cloning path strings into diagnostics or collected facts;
//! - [`LineIndex`] maps byte offsets to one-based line/column pairs for rendering;
//! - [`Name`] is an immutable, shareable identifier (`Arc<str>`).
//!
//! The crate deliberately has no dependency on the parser or the game model.

#![deny(missing_docs)]

mod encoding;
mod file;
mod line_index;
mod name;
mod source;
mod span;

pub use encoding::Encoding;
pub use file::{FileId, FileSpan};
pub use line_index::{LineColumn, LineIndex};
pub use name::Name;
pub use source::SourceText;
pub use span::Span;
