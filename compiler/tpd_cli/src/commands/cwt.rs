//! `cwt` command.

use std::collections::BTreeMap;
use std::io::Write;

use tpd_syntax::{AstNode, SourceFile, debug_tree, parse_cwt};

use super::{Command, write_syntax_errors};
use crate::cli::CwtArgs;
use crate::context;
use crate::error::CliError;
use crate::render;

impl Command for CwtArgs {
    fn run(&self, out: &mut dyn Write, err: &mut dyn Write) -> Result<i32, CliError> {
        let mut failures = 0_usize;
        for path in &self.files {
            let bytes = context::read_bytes(path)?;
            let parse = parse_cwt(&bytes);
            let lines = parse.line_index();
            write_syntax_errors(err, &path.display().to_string(), &lines, parse.errors());
            if self.tree {
                render::line(out, debug_tree(&parse.syntax()));
            }
            if !parse.errors().is_empty() {
                failures = failures.saturating_add(1);
                continue;
            }
            let Some(source) = SourceFile::cast(parse.syntax()) else {
                continue;
            };
            let mut counts: BTreeMap<String, usize> = BTreeMap::new();
            let mut total = 0_usize;
            for statement in source.statements() {
                let key = statement
                    .key_token()
                    .map_or_else(String::new, |token| token.text().to_owned());
                let kind = key.split('[').next().unwrap_or(key.as_str()).to_owned();
                *counts.entry(kind).or_insert(0) += 1;
                total = total.saturating_add(1);
            }
            render::line(out, format!("{}: {total} entries", path.display()));
            for (kind, count) in counts {
                render::line(out, format!("  {kind}: {count}"));
            }
        }
        Ok(if failures > 0 { 1 } else { 0 })
    }
}
