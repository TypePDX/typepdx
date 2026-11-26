//! TypePDX command-line interface.
//!
//! [`run`] parses `std::env::args` and executes one subcommand; [`run_with`] is the same
//! pipeline with explicit arguments and output sinks, used by integration tests.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

pub mod cache;
mod cli;
mod commands;
mod context;
pub mod error;
mod render;

use std::io::{self, Write};
use std::process::ExitCode;

use clap::Parser;

pub use cli::Cli;
pub use error::CliError;

/// Parses process arguments and runs the requested command.
#[must_use]
pub fn run() -> ExitCode {
    let cli = Cli::parse();
    let mut out = io::stdout();
    let mut err = io::stderr();
    match commands::dispatch(&cli, &mut out, &mut err) {
        Ok(code) => exit_code(code),
        Err(error) => {
            let _ = writeln!(err, "error: {error}");
            exit_code(i32::from(error.exit_code()))
        }
    }
}

/// Runs a command line with explicit sinks, for tests.
///
/// # Errors
///
/// Returns a [`CliError`] when the command cannot run; commands that ran and found problems
/// return `Ok(1)`.
pub fn run_with(args: &[&str], out: &mut dyn Write, err: &mut dyn Write) -> Result<i32, CliError> {
    let cli = Cli::try_parse_from(args).map_err(|error| CliError::usage(error.to_string()))?;
    commands::dispatch(&cli, out, err)
}

fn exit_code(code: i32) -> ExitCode {
    ExitCode::from(u8::try_from(code).unwrap_or(2))
}
