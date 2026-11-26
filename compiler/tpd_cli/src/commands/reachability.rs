//! `reachability` command.

use std::io::Write;

use tpd_analysis::focus_reachability;

use super::Command;
use crate::cli::ReachabilityArgs;
use crate::context;
use crate::error::CliError;
use crate::render;

impl Command for ReachabilityArgs {
    fn run(&self, out: &mut dyn Write, err: &mut dyn Write) -> Result<i32, CliError> {
        let project = context::load_project(&self.project, err)?;
        let report = focus_reachability(&project)?;
        render::line(
            out,
            format!(
                "focus trees: {}, focuses: {}, roots: {}, reachable: {}, unreachable: {}",
                report.trees,
                report.focus_count,
                report.roots,
                report.reachable,
                report.unreachable.len()
            ),
        );
        for focus in report.unreachable.iter().take(self.limit_or_all()) {
            render::line(
                out,
                format!(
                    "unreachable `{}` in tree `{}` ({})",
                    focus.id,
                    focus.tree,
                    render::file_path(&project, focus.site)
                ),
            );
        }
        if let Some(path) = &self.out {
            context::write_text(path, &format!("{}\n", report.to_json_pretty(&project)?))?;
        }
        Ok(0)
    }
}

impl ReachabilityArgs {
    fn limit_or_all(&self) -> usize {
        if self.limit == 0 {
            usize::MAX
        } else {
            self.limit
        }
    }
}
