//! `cache` command.

use std::collections::BTreeMap;
use std::io::Write;

use super::Command;
use crate::cache::Cache;
use crate::cli::{CacheAction, CacheArgs};
use crate::error::CliError;
use crate::render;

impl Command for CacheArgs {
    fn run(&self, out: &mut dyn Write, _err: &mut dyn Write) -> Result<i32, CliError> {
        let root = self
            .dir
            .clone()
            .unwrap_or_else(|| Cache::discover(false).root().to_path_buf());
        let cache = Cache::at(root, true);
        match self.action {
            CacheAction::Status => {
                let entries = cache.entries();
                if entries.is_empty() {
                    render::line(out, format!("cache: {} (empty)", cache.root().display()));
                    return Ok(0);
                }
                let mut groups: BTreeMap<String, (usize, u64)> = BTreeMap::new();
                for entry in &entries {
                    let group = groups.entry(entry.namespace.clone()).or_insert((0, 0));
                    group.0 = group.0.saturating_add(1);
                    group.1 = group.1.saturating_add(entry.bytes);
                }
                render::line(out, format!("cache: {}", cache.root().display()));
                for (namespace, (count, bytes)) in &groups {
                    render::line(
                        out,
                        format!("  {namespace}: {count} entries, {bytes} bytes"),
                    );
                }
                let total_bytes: u64 = entries.iter().map(|entry| entry.bytes).sum();
                render::line(
                    out,
                    format!("  total: {} entries, {total_bytes} bytes", entries.len()),
                );
                Ok(0)
            }
            CacheAction::Clean => {
                let removed = cache.clean();
                render::line(
                    out,
                    format!(
                        "removed {removed} cache entries from {}",
                        cache.root().display()
                    ),
                );
                Ok(0)
            }
        }
    }
}
