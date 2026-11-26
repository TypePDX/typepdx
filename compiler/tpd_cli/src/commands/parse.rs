//! `parse` command.

use std::io::Write;

use tpd_span::SourceText;
use tpd_syntax::{AstNode, LexMode, SourceFile, debug_tree, lex, parse_cwt, parse_pdx};

use super::{Command, write_syntax_errors};
use crate::cli::ParseArgs;
use crate::context;
use crate::error::CliError;
use crate::render;

impl Command for ParseArgs {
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
            let text = SourceText::decode(&bytes).text().to_owned();
            let mode = if self.cwt { LexMode::Cwt } else { LexMode::Pdx };
            if self.tokens {
                let lexed = lex(&text, mode);
                for token in &lexed.tokens {
                    render::line(
                        out,
                        format!(
                            "{:?} {}..{}",
                            token.kind,
                            token.span.start(),
                            token.span.end()
                        ),
                    );
                }
                write_syntax_errors(err, &path.display().to_string(), &lines, &lexed.errors);
            }
            if self.tree {
                render::line(out, debug_tree(&parse.syntax()));
            }
            write_syntax_errors(err, &path.display().to_string(), &lines, parse.errors());
            if !parse.errors().is_empty() {
                failures = failures.saturating_add(1);
            }
            let items = SourceFile::cast(parse.syntax())
                .map(|file| file.statements().count())
                .unwrap_or(0);
            render::line(
                out,
                format!(
                    "{}: {} B, {} CST items, {} syntax errors",
                    path.display(),
                    bytes.len(),
                    items,
                    parse.errors().len()
                ),
            );
        }
        Ok(if failures > 0 { 1 } else { 0 })
    }
}
