//! `format` command.

use std::io::Write;

use tpd_syntax::{AstNode, Formatter, SourceFile, parse_pdx};

use super::{Command, write_syntax_errors};
use crate::cli::FormatArgs;
use crate::context;
use crate::error::CliError;
use crate::render;

impl Command for FormatArgs {
    fn run(&self, out: &mut dyn Write, err: &mut dyn Write) -> Result<i32, CliError> {
        if self.check && self.write {
            return Err(CliError::usage(
                "`--check` and `--write` are mutually exclusive",
            ));
        }
        let formatter = Formatter::new(self.style.style());
        let mut failures = 0_usize;
        for path in &self.files {
            let bytes = context::read_bytes(path)?;
            let parse = parse_pdx(&bytes);
            if !parse.errors().is_empty() {
                write_syntax_errors(
                    err,
                    &path.display().to_string(),
                    &parse.line_index(),
                    parse.errors(),
                );
                failures = failures.saturating_add(1);
                continue;
            }
            let Some(source) = SourceFile::cast(parse.syntax()) else {
                failures = failures.saturating_add(1);
                continue;
            };
            let formatted = formatter.format(&source);
            let changed = formatted.as_bytes() != parse.to_bytes().as_slice();
            if self.check {
                if changed {
                    render::line(out, format!("would reformat {}", path.display()));
                    failures = failures.saturating_add(1);
                }
            } else if self.write {
                if changed {
                    std::fs::write(path, formatted.as_bytes()).map_err(|source| {
                        CliError::Write {
                            path: path.clone(),
                            source,
                        }
                    })?;
                    render::line(out, format!("reformatted {}", path.display()));
                }
            } else {
                let _ = out.write_all(formatted.as_bytes());
            }
        }
        Ok(if failures > 0 { 1 } else { 0 })
    }
}
