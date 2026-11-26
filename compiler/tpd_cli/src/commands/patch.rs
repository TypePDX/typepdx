//! `patch` command.

use std::io::Write;
use std::path::PathBuf;

use tpd_edit::{PatchOptions, PatchSpec, apply_patches};

use super::Command;
use crate::cli::PatchArgs;
use crate::context;
use crate::error::CliError;
use crate::render;

impl Command for PatchArgs {
    fn run(&self, out: &mut dyn Write, err: &mut dyn Write) -> Result<i32, CliError> {
        let project = context::load_project(&self.project, err)?;
        let spec = PatchSpec::from_path(&self.spec)?;
        let out_dir = self
            .out
            .clone()
            .unwrap_or_else(|| PathBuf::from("target/patched"));
        let report = apply_patches(
            &project,
            &spec,
            &PatchOptions {
                out_dir,
                format: self.format,
                dry_run: self.dry_run,
            },
        )?;
        for action in &report.actions {
            let status = match &action.status {
                tpd_edit::PatchStatus::Applied => "applied".to_owned(),
                tpd_edit::PatchStatus::Unchanged => "unchanged".to_owned(),
                tpd_edit::PatchStatus::Failed(message) => format!("failed: {message}"),
            };
            render::line(
                out,
                format!(
                    "patch {} {} {} {}: {status}",
                    action.patch,
                    action.op.label(),
                    action.file,
                    action.path
                ),
            );
        }
        for written in &report.written {
            render::line(out, format!("wrote {written}"));
        }
        for error in &report.errors {
            let _ = writeln!(err, "error: {error}");
        }
        if let Some(path) = &self.json_out {
            context::write_json(path, &serde_json::to_value(&report)?)?;
        }
        Ok(if report.has_failures() { 1 } else { 0 })
    }
}
