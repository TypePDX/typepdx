//! `jump-table` command.

use std::io::Write;

use serde_json::Value;
use tpd_analysis::JumpTable;

use super::Command;
use crate::cache::Cache;
use crate::cli::JumpTableArgs;
use crate::context;
use crate::error::CliError;
use crate::render;

impl Command for JumpTableArgs {
    fn run(&self, out: &mut dyn Write, err: &mut dyn Write) -> Result<i32, CliError> {
        self.project.require_schema_source()?;
        let cache = Cache::discover(self.project.no_cache);
        let schema = context::load_schema(&self.project, &cache)?;
        let project = if self.project.game.is_some() || !self.project.mods.is_empty() {
            Some(context::load_project(&self.project, err)?)
        } else {
            None
        };
        let index = match &project {
            Some(project) => Some(context::build_index(project, &schema, &cache)?),
            None => None,
        };
        let table = JumpTable::from_schema(&schema, index.as_ref());
        let summary = table.summary()?;
        context::write_text(&self.out, &format!("{}\n", table.to_json_pretty()?))?;
        if let Some(path) = &self.summary_out {
            context::write_json(path, &serde_json::to_value(&summary)?)?;
        }
        render::line(
            out,
            format!(
                "jump table: {} entries, {} collisions, digest {}",
                summary.total, summary.collisions, summary.hash
            ),
        );
        render::line(
            out,
            format!(
                "wrote {} ({} bytes)",
                self.out.display(),
                table.to_json_pretty()?.len()
            ),
        );
        if let Some(path) = &self.verify {
            let text = context::read_text(path)?;
            let expected: Value = serde_json::from_str(&text).map_err(|source| CliError::Json {
                path: path.clone(),
                source,
            })?;
            let expected_hash = expected
                .get("hash")
                .and_then(Value::as_str)
                .unwrap_or_default();
            if expected_hash != summary.hash {
                let _ = writeln!(
                    err,
                    "error: jump table digest mismatch: committed {expected_hash}, built {}",
                    summary.hash
                );
                return Ok(1);
            }
            render::line(out, "jump table digest matches the committed summary");
        }
        Ok(0)
    }
}
