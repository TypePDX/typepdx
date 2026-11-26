//! `verify` command.

use std::io::Write;

use tpd_syntax::{parse_cwt, parse_pdx};

use super::{Command, write_syntax_errors};
use crate::cli::VerifyArgs;
use crate::context;
use crate::error::CliError;
use crate::render;

impl Command for VerifyArgs {
    fn run(&self, out: &mut dyn Write, err: &mut dyn Write) -> Result<i32, CliError> {
        let mut failures = 0_usize;
        for path in &self.files {
            let bytes = context::read_bytes(path)?;
            let parse = if self.cwt {
                parse_cwt(&bytes)
            } else {
                parse_pdx(&bytes)
            };
            let lines = parse.line_index();
            write_syntax_errors(err, &path.display().to_string(), &lines, parse.errors());
            let printed = parse.to_bytes();
            match printed
                .iter()
                .zip(bytes.iter())
                .position(|(left, right)| left != right)
            {
                Some(offset) => {
                    failures = failures.saturating_add(1);
                    render::line(
                        out,
                        format!("FAIL {}: first difference at byte {offset}", path.display()),
                    );
                }
                None if printed.len() != bytes.len() => {
                    failures = failures.saturating_add(1);
                    render::line(
                        out,
                        format!(
                            "FAIL {}: length {} != {}",
                            path.display(),
                            printed.len(),
                            bytes.len()
                        ),
                    );
                }
                None => render::line(
                    out,
                    format!("OK {} ({} bytes)", path.display(), bytes.len()),
                ),
            }
        }
        Ok(if failures > 0 { 1 } else { 0 })
    }
}
