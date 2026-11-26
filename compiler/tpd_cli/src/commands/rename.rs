//! `rename` command.

use std::io::Write;
use std::path::PathBuf;

use tpd_span::Name;

use super::Command;
use crate::cache::Cache;
use crate::cli::RenameArgs;
use crate::context;
use crate::error::CliError;
use crate::render;

impl Command for RenameArgs {
    fn run(&self, out: &mut dyn Write, err: &mut dyn Write) -> Result<i32, CliError> {
        self.project.require_schema_source()?;
        let cache = Cache::discover(self.project.no_cache);
        let project = context::load_project(&self.project, err)?;
        let schema = context::load_schema(&self.project, &cache)?;
        let index = context::build_index(&project, &schema, &cache)?;
        let old = Name::new(self.old.as_str());
        let new = Name::new(self.new.as_str());
        let plan = match tpd_edit::plan_rename(&project, &index, self.kind.kind(), &old, &new) {
            Ok(plan) => plan,
            Err(tpd_edit::EditError::RenameTargetNotFound { name }) => {
                let _ = writeln!(err, "error: `{name}` is not defined in the project");
                return Ok(1);
            }
            Err(tpd_edit::EditError::RenameConflict { name }) => {
                let _ = writeln!(err, "error: `{name}` already exists; refusing to rename");
                return Ok(1);
            }
            Err(error) => return Err(CliError::Edit(error)),
        };
        render::line(
            out,
            format!(
                "rename `{old}` -> `{new}`: {} definition(s), {} reference(s), {} skipped occurrence(s)",
                plan.definitions, plan.references, plan.skipped
            ),
        );
        for edit in plan
            .edits
            .iter()
            .take(if 40 == 0 { usize::MAX } else { 40 })
        {
            render::line(
                out,
                format!(
                    "{} {}:{}",
                    rename_role_label(edit.role),
                    edit.file,
                    edit.span.start()
                ),
            );
        }
        if let Some(path) = &self.json_out {
            context::write_text(path, &format!("{}\n", plan.to_json_pretty()?))?;
        }
        if self.write {
            let out_dir = self
                .out
                .clone()
                .unwrap_or_else(|| PathBuf::from("target/renamed"));
            let written = tpd_edit::apply_rename(&project, &plan, &out_dir)?;
            for file in &written {
                render::line(
                    out,
                    format!("wrote {}", out_dir.join(file.as_str()).display()),
                );
            }
            render::line(out, format!("{} file(s) written", written.len()));
        }
        if plan.edits.is_empty() {
            let _ = writeln!(err, "error: no occurrences found for `{old}`");
            return Ok(1);
        }
        Ok(0)
    }
}

fn rename_role_label(role: tpd_edit::RenameRole) -> &'static str {
    match role {
        tpd_edit::RenameRole::Definition => "definition",
        tpd_edit::RenameRole::Reference => "reference",
    }
}
