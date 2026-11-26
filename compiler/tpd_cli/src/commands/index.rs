//! `index` command.

use std::io::Write;

use serde_json::json;
use tpd_session::SessionOptions;

use super::Command;
use crate::cache::Cache;
use crate::cli::IndexArgs;
use crate::context;
use crate::error::CliError;
use crate::render;

impl Command for IndexArgs {
    fn run(&self, out: &mut dyn Write, err: &mut dyn Write) -> Result<i32, CliError> {
        self.project.require_schema_source()?;
        let cache = Cache::discover(self.project.no_cache);
        let session = context::open_session(&self.project, &cache, err, SessionOptions::default())?;
        let indexed = context::index_session(session, &cache)?;
        context::print_index_stats(&indexed.index_work(), err);
        let project = indexed.project();
        let schema = indexed.schema();
        let index = indexed.index();
        render::line(
            out,
            format!(
                "index: {} files, {} definitions, {} duplicates",
                index.stats.files_parsed,
                index.stats.definitions,
                index.duplicates.len()
            ),
        );
        let counts = index.type_counts();
        let shown = if self.top == 0 {
            counts.len()
        } else {
            self.top.min(counts.len())
        };
        for (type_name, count) in counts.iter().take(shown) {
            render::line(out, format!("{type_name}: {count}"));
        }
        for duplicate in index.duplicates.iter().take(10) {
            let _ = writeln!(
                err,
                "warning: duplicate {} `{}` in {} (first in {})",
                duplicate.type_name,
                duplicate.name,
                render::file_path(project, duplicate.duplicate.site),
                render::file_path(project, duplicate.first.site)
            );
        }
        if let Some(path) = &self.out {
            let value = json!({
                "project": render::project_value(project),
                "schema": render::schema_value(schema),
                "index": render::index_value(project, index),
            });
            context::write_json(path, &value)?;
        }
        Ok(0)
    }
}
