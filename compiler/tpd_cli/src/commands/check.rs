//! `check` command.

use std::collections::HashMap;
use std::io::Write;

use tpd_check::{CheckOptions, Code, check, expand_deny_codes};
use tpd_session::SessionOptions;
use tpd_span::{LineIndex, Name};

use super::{Command, baseline_keys, diagnostic_key, is_mod_file, take_limit};
use crate::cache::Cache;
use crate::cli::{AnalysisKind, CheckArgs, LayerScope};
use crate::context;
use crate::error::CliError;
use crate::render;

impl Command for CheckArgs {
    fn run(&self, out: &mut dyn Write, err: &mut dyn Write) -> Result<i32, CliError> {
        let cache = Cache::discover(self.project.no_cache);
        let baseline_text = match &self.baseline {
            Some(path) => Some(context::read_text(path)?),
            None => None,
        };
        let deny = expand_deny_codes(self.deny.iter().map(String::as_str))
            .map_err(|error| CliError::usage(error.to_string()))?;
        let dataflow = self.analysis.contains(&AnalysisKind::Dataflow)
            || deny.contains(&Code::TempVariableRead)
            || deny.contains(&Code::EventTargetRead);
        let dlc_gate =
            self.analysis.contains(&AnalysisKind::DlcGate) || deny.contains(&Code::DlcWithoutGuard);

        let session = context::open_session(
            &self.project,
            &cache,
            err,
            SessionOptions {
                include: None,
                dataflow,
            },
        )?;
        let indexed = context::index_session(session, &cache)?;
        let resolved_session = context::resolve_session(indexed)?;
        context::print_stats(&resolved_session.stats(), err);
        let project = resolved_session.project();
        let schema = resolved_session.schema();
        let index = resolved_session.index();
        let resolved = resolved_session.resolution();
        let world = resolved_session.world();
        let options = CheckOptions {
            strict: self.strict,
            check_shapes: self.strict_shapes,
            deny_codes: deny,
            allow_unknown: self.allow.iter().map(Name::new).collect(),
            analysis_dataflow: dataflow,
            analysis_dead_code: true,
            analysis_dlc_gate: dlc_gate,
        };
        let mut report = check(project, schema, index, resolved, &options, Some(world));

        let before_scope = report.diagnostics.len();
        report.retain(|diagnostic| match self.scope {
            LayerScope::All => true,
            LayerScope::Mods => is_mod_file(project, diagnostic),
            LayerScope::Vanilla => !is_mod_file(project, diagnostic),
        });
        let scope_ignored = before_scope.saturating_sub(report.diagnostics.len());
        let baseline_ignored = match &baseline_text {
            Some(text) => {
                let keys = baseline_keys(text)?;
                let before = report.diagnostics.len();
                report.retain(|diagnostic| !keys.contains(&diagnostic_key(project, diagnostic)));
                before.saturating_sub(report.diagnostics.len())
            }
            None => 0,
        };

        let mut summary = vec![
            format!(
                "project: game {} with {} layer(s)",
                project
                    .world
                    .game_version
                    .as_ref()
                    .map_or_else(|| "unknown".to_owned(), ToString::to_string),
                project.layer_labels().len()
            ),
            format!(
                "index: {} files, {} definitions, {} duplicates",
                index.stats.files_parsed,
                index.stats.definitions,
                index.duplicates.len()
            ),
            format!(
                "worlds: {} dimensions ({} dynamic), {} configurations",
                world.dimensions.len(),
                world.dynamic_count(),
                world.world_count()
            ),
            format!(
                "diagnostics: {} error(s), {} warning(s)",
                report.stats.errors, report.stats.warnings
            ),
        ];
        for (code, count) in &report.stats.by_code {
            summary.push(format!("  {}: {count}", code.as_str()));
        }
        if baseline_text.is_some() {
            summary.push(format!(
                "baseline: {baseline_ignored} existing diagnostic(s) ignored"
            ));
        }
        if self.scope != LayerScope::All {
            summary.push(format!(
                "scope {}: {scope_ignored} diagnostic(s) outside scope",
                self.scope.label()
            ));
        }
        for line in &summary {
            render::line(out, line);
        }

        let mut line_indices: HashMap<tpd_span::FileId, LineIndex> = HashMap::new();
        let diagnostics: Vec<String> = report
            .diagnostics
            .iter()
            .map(|diagnostic| render::diagnostic_line(project, diagnostic, &mut line_indices))
            .collect();
        for line in take_limit(&diagnostics, self.limit) {
            render::line(out, line);
        }
        if let Some(path) = &self.out {
            let report_value = render::check_report_value(
                project,
                schema,
                index,
                resolved,
                &report,
                Some(world),
                &mut line_indices,
            );
            context::write_json(path, &report_value)?;
        }
        if let Some(path) = &self.sarif {
            let report_value = render::check_report_value(
                project,
                schema,
                index,
                resolved,
                &report,
                Some(world),
                &mut line_indices,
            );
            context::write_json(path, &render::sarif_from_report(&report_value))?;
        }
        Ok(if report.has_errors() { 1 } else { 0 })
    }
}
