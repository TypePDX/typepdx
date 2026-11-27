//! `callgraph` command.

use std::io::Write;

use super::{Command, load_resolved};
use crate::cache::Cache;
use crate::cli::CallGraphArgs;
use crate::context;
use crate::error::CliError;
use crate::render;

impl Command for CallGraphArgs {
    fn run(&self, out: &mut dyn Write, err: &mut dyn Write) -> Result<i32, CliError> {
        let cache = Cache::discover(self.project.no_cache);
        let session = load_resolved(&self.project, &cache, err, false)?;
        let project = session.project();
        let report = session.callgraph();
        if let Some(path) = &self.out {
            context::write_text(path, &format!("{}\n", report.to_json_pretty(project)?))?;
        }
        render::line(
            out,
            format!(
                "call graph: {} files, {} definitions, {} calls ({} roots, {} dynamic), reachable {}, dead {}",
                report.files,
                report.nodes.len(),
                report.edges.len(),
                report.roots,
                report.dynamic_calls,
                report.reachable,
                report.dead.len()
            ),
        );
        let limit = if self.limit == 0 {
            usize::MAX
        } else {
            self.limit
        };
        if !self.dead_only {
            for node in report.nodes.iter().take(limit) {
                render::line(
                    out,
                    format!(
                        "{} `{}` ({}): {}",
                        callable_kind(node.kind),
                        node.name,
                        render::file_layer(project, node.site),
                        render::file_path(project, node.site)
                    ),
                );
            }
        }
        for name in report.dead.iter().take(limit) {
            let location = report
                .nodes
                .iter()
                .find(|node| node.name == *name)
                .map(|node| {
                    // No line index is built for the whole project here; report the definition
                    // site as a file plus byte offset rather than printing a byte count as a
                    // line number.
                    format!(
                        "{} byte {}",
                        render::file_path(project, node.site),
                        node.site.span.start()
                    )
                })
                .unwrap_or_default();
            render::line(out, format!("dead `{name}` ({location})"));
        }
        if report.dynamic_calls > 0 {
            render::line(
                out,
                format!(
                    "warning: {} dynamic call(s) contain `$`; the dead list may be incomplete",
                    report.dynamic_calls
                ),
            );
        }
        Ok(0)
    }
}

fn callable_kind(kind: tpd_resolve::CallableKind) -> &'static str {
    match kind {
        tpd_resolve::CallableKind::ScriptedEffect => "scripted_effect",
        tpd_resolve::CallableKind::ScriptedTrigger => "scripted_trigger",
    }
}
