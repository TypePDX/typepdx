//! `dataflow` command.

use std::io::Write;

use super::{Command, load_resolved};
use crate::cache::Cache;
use crate::cli::DataflowArgs;
use crate::context;
use crate::error::CliError;
use crate::render;

impl Command for DataflowArgs {
    fn run(&self, out: &mut dyn Write, err: &mut dyn Write) -> Result<i32, CliError> {
        let cache = Cache::discover(self.project.no_cache);
        let session = load_resolved(&self.project, &cache, err, true)?;
        let project = session.project();
        let Some(report) = session.dataflow() else {
            return Err(CliError::usage("dataflow facts were not collected"));
        };
        render::line(
            out,
            format!(
                "dataflow: {} files, {} variable writes, {} reads, {} issues",
                report.files,
                report.write_count(),
                report.read_count(),
                report.issues.len()
            ),
        );
        for issue in report.issues.iter().take(self.limit_or_all()) {
            render::line(
                out,
                format!(
                    "{}:{} {}: {}",
                    render::file_path(project, issue.site),
                    issue.site.span.start(),
                    issue.code.as_str(),
                    issue.message
                ),
            );
        }
        if let Some(path) = &self.out {
            context::write_text(path, &format!("{}\n", report.to_json_pretty(project)?))?;
        }
        Ok(0)
    }
}

impl DataflowArgs {
    fn limit_or_all(&self) -> usize {
        if self.limit == 0 {
            usize::MAX
        } else {
            self.limit
        }
    }
}
