//! `schema` command.

use std::io::Write;

use super::Command;
use crate::cache::Cache;
use crate::cli::SchemaArgs;
use crate::context;
use crate::error::CliError;
use crate::render;

impl Command for SchemaArgs {
    fn run(&self, out: &mut dyn Write, _err: &mut dyn Write) -> Result<i32, CliError> {
        let cache = Cache::discover(self.no_cache);
        let schema = context::generated_schema(&self.config, self.lock.as_deref(), &cache)?;
        let stats = &schema.stats;
        render::line(
            out,
            format!(
                "config: {} files, {} top-level entries",
                stats.cwt_files, stats.cwt_entries
            ),
        );
        render::line(
            out,
            format!(
                "effects: {} ({} overloads), triggers: {} ({} overloads)",
                stats.effects, stats.effect_overloads, stats.triggers, stats.trigger_overloads
            ),
        );
        render::line(
            out,
            format!(
                "modifiers: {} ({} categories), scopes: {}, types: {}, enums: {}, value sets: {}, links: {}",
                stats.modifiers,
                stats.modifier_categories,
                stats.scopes,
                stats.types,
                stats.enums,
                stats.values,
                stats.links
            ),
        );
        render::line(
            out,
            format!(
                "provenance: {} @ {} ({})",
                schema.provenance.repo, schema.provenance.commit, schema.provenance.pinned_at
            ),
        );
        let summary = schema.summary()?;
        render::line(out, format!("digest: {}", summary.digest));
        if let Some(path) = &self.out {
            context::write_text(path, &schema.to_json_pretty()?)?;
        }
        if let Some(path) = &self.summary {
            let json = serde_json::to_value(&summary)?;
            context::write_json(path, &json)?;
        }
        Ok(0)
    }
}
