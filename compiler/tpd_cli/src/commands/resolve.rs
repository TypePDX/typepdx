//! `resolve` command.

use std::collections::BTreeMap;
use std::io::Write;

use serde_json::json;

use super::{Command, load_resolved, take_limit};
use crate::cache::Cache;
use crate::cli::ResolveArgs;
use crate::context;
use crate::error::CliError;
use crate::render;

impl Command for ResolveArgs {
    fn run(&self, out: &mut dyn Write, err: &mut dyn Write) -> Result<i32, CliError> {
        let cache = Cache::discover(self.project.no_cache);
        let session = load_resolved(&self.project, &cache, err, false)?;
        let project = session.project();
        let schema = session.schema();
        let index = session.index();
        let resolved = session.resolution();
        let stats = &resolved.stats;
        render::line(
            out,
            format!(
                "resolve: {} files ({} with syntax errors), {} effect calls, {} trigger calls, {} scripted calls",
                stats.files_parsed,
                stats.files_with_syntax_errors,
                stats.effect_calls,
                stats.trigger_calls,
                stats.scripted_calls
            ),
        );
        render::line(
            out,
            format!(
                "unknown calls: {}, references: {}, scope violations: {}",
                stats.unknown_calls, stats.references, stats.scope_violations
            ),
        );
        let mut unknown: Vec<(&str, usize)> = resolved
            .unknown_calls
            .iter()
            .map(|call| (call.name.as_str(), call.count))
            .collect();
        unknown.sort_by(|left, right| right.1.cmp(&left.1).then_with(|| left.0.cmp(right.0)));
        for (name, count) in take_limit(&unknown, self.top) {
            render::line(out, format!("unknown `{name}`: {count}"));
        }
        let mut scopes: Vec<(String, usize)> = Vec::new();
        for violation in &resolved.scope_violations {
            let key = format!("{} in {}", violation.name, violation.scope);
            if let Some(entry) = scopes.iter_mut().find(|entry| entry.0 == key) {
                entry.1 = entry.1.saturating_add(1);
            } else {
                scopes.push((key, 1));
            }
        }
        scopes.sort_by(|left, right| right.1.cmp(&left.1).then_with(|| left.0.cmp(&right.0)));
        for (name, count) in take_limit(&scopes, self.top) {
            render::line(out, format!("scope `{name}`: {count}"));
        }
        let mut kinds: BTreeMap<&str, usize> = BTreeMap::new();
        for reference in &resolved.references {
            *kinds.entry(reference.kind.label()).or_insert(0) += reference.count;
        }
        let mut kinds: Vec<(&str, usize)> = kinds.into_iter().collect();
        kinds.sort_by(|left, right| right.1.cmp(&left.1).then_with(|| left.0.cmp(right.0)));
        for (kind, count) in take_limit(&kinds, self.top) {
            render::line(out, format!("reference {kind}: {count}"));
        }
        if let Some(path) = &self.out {
            let value = json!({
                "project": render::project_value(project),
                "schema": render::schema_value(schema),
                "index": render::index_value(project, index),
                "resolve": render::resolve_value(resolved),
            });
            context::write_json(path, &value)?;
        }
        Ok(0)
    }
}
