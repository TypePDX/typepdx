//! Diagnostics shared by all TypePDX compiler stages.
//!
//! One [`Diagnostic`] type, one [`Code`] set and one severity model cover the parser, the
//! resolver, the checker and the `.tpd` front end. A stage fills a [`DiagnosticSink`]; the CLI
//! decides how to render, count or suppress the result. Repair information travels as
//! [`DiagnosticData`] so consumers never parse messages back into structure.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod code;
mod diagnostic;
mod site;
pub mod suggest;

pub use code::Code;
pub use diagnostic::{Diagnostic, DiagnosticSink, Severity, SiteOrder};
pub use site::{DiagnosticData, DiagnosticSite, MissingLocalisation, Suggestion};
