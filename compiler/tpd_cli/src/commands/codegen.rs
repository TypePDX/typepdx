//! `codegen` command.

use std::io::Write;
use std::path::PathBuf;

use tpd_edit::{CodegenSpec, generate_selected, write_generated};

use super::Command;
use crate::cli::CodegenArgs;
use crate::context;
use crate::error::CliError;
use crate::render;

impl Command for CodegenArgs {
    fn run(&self, out: &mut dyn Write, err: &mut dyn Write) -> Result<i32, CliError> {
        let project = context::load_project(&self.project, err)?;
        let spec = CodegenSpec::from_path(&self.spec)?;
        let out_dir = self
            .out
            .clone()
            .unwrap_or_else(|| PathBuf::from("target/generated"));
        let files = generate_selected(&spec, &project, &self.only)?;
        let report = write_generated(files, &out_dir, self.check)?;
        for file in &report.files {
            render::line(
                out,
                format!(
                    "{}: {} ({} bytes)",
                    file.generator,
                    file.path.display(),
                    file.contents.len()
                ),
            );
        }
        for written in &report.written {
            render::line(out, format!("wrote {}", written.display()));
        }
        for mismatched in &report.mismatched {
            render::line(out, format!("would regenerate {}", mismatched.display()));
        }
        if let Some(path) = &self.json_out {
            context::write_text(path, &format!("{}\n", report.to_json_pretty()?))?;
        }
        Ok(if report.is_clean() { 0 } else { 1 })
    }
}
