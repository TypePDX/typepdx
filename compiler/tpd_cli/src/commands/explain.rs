//! `explain` command.

use std::io::Write;

use super::{
    Command, cardinality_text, find_key, first_line, join_names, rule_field_count, severity_text,
    shape_text,
};
use crate::cache::Cache;
use crate::cli::ExplainArgs;
use crate::context;
use crate::error::CliError;
use crate::render;

impl Command for ExplainArgs {
    fn run(&self, out: &mut dyn Write, err: &mut dyn Write) -> Result<i32, CliError> {
        self.project.require_schema_source()?;
        let cache = Cache::discover(self.project.no_cache);
        let schema = context::load_schema(&self.project, &cache)?;
        let name = self.name.as_str();
        render::line(
            out,
            format!(
                "schema: {} @ {} ({})",
                schema.provenance.repo, schema.provenance.commit, schema.provenance.pinned_at
            ),
        );
        let mut found = false;
        if let Some(key) = find_key(schema.effects.keys(), name) {
            found = true;
            render::line(
                out,
                format!("effect `{key}` — {} overload(s)", schema.effects[key].len()),
            );
            for (index, overload) in schema.effects[key].iter().enumerate() {
                render::line(
                    out,
                    format!(
                        "  #{} scopes: {}; out: {}; cardinality: {}; severity: {}; dlc: {}; source: {}:{}",
                        index.saturating_add(1),
                        join_names(&overload.scopes),
                        overload
                            .scope_out
                            .as_ref()
                            .map_or_else(|| "none".to_owned(), ToString::to_string),
                        cardinality_text(&overload.cardinality),
                        severity_text(overload.severity),
                        overload
                            .requires_dlc
                            .as_ref()
                            .map_or_else(|| "none".to_owned(), ToString::to_string),
                        overload.loc.file,
                        overload.loc.span.start()
                    ),
                );
                render::line(out, format!("    shape: {}", shape_text(&overload.rhs, 0)));
                if !overload.docs.is_empty() {
                    render::line(out, format!("    docs: {}", first_line(&overload.docs)));
                }
            }
        }
        if let Some(key) = find_key(schema.triggers.keys(), name) {
            found = true;
            render::line(
                out,
                format!(
                    "trigger `{key}` — {} overload(s)",
                    schema.triggers[key].len()
                ),
            );
            for (index, overload) in schema.triggers[key].iter().enumerate() {
                render::line(
                    out,
                    format!(
                        "  #{} scopes: {}; cardinality: {}; severity: {}; dlc: {}; source: {}:{}",
                        index.saturating_add(1),
                        join_names(&overload.scopes),
                        cardinality_text(&overload.cardinality),
                        severity_text(overload.severity),
                        overload
                            .requires_dlc
                            .as_ref()
                            .map_or_else(|| "none".to_owned(), ToString::to_string),
                        overload.loc.file,
                        overload.loc.span.start()
                    ),
                );
                render::line(out, format!("    shape: {}", shape_text(&overload.rhs, 0)));
            }
        }
        if let Some(key) = find_key(schema.types.keys(), name) {
            found = true;
            let type_def = &schema.types[key];
            render::line(
                out,
                format!(
                    "type `{key}`: path {}, name_field {}, filters [{}], skip_roots [{}], unique {}, source {}:{}",
                    if type_def.path.as_str().is_empty() {
                        "<none>"
                    } else {
                        type_def.path.as_str()
                    },
                    type_def
                        .name_field
                        .as_ref()
                        .map_or_else(|| "<key>".to_owned(), ToString::to_string),
                    join_names(&type_def.type_key_filter),
                    join_names(&type_def.skip_root_keys),
                    type_def.unique,
                    type_def.loc.file,
                    type_def.loc.span.start()
                ),
            );
            let fields = rule_field_count(&type_def.rule);
            render::line(
                out,
                format!("  definition rule: {fields} declared field(s)"),
            );
            if !type_def.subtypes.is_empty() {
                render::line(
                    out,
                    format!(
                        "  subtypes: {}",
                        type_def
                            .subtypes
                            .iter()
                            .map(|subtype| subtype.name.to_string())
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                );
            }
        }
        if let Some(key) = find_key(schema.enums.keys(), name) {
            found = true;
            render::line(
                out,
                format!(
                    "enum `{key}`: {} value(s): {}",
                    schema.enums[key].len(),
                    join_names(&schema.enums[key])
                ),
            );
        }
        if let Some(key) = find_key(schema.values.keys(), name) {
            found = true;
            render::line(
                out,
                format!(
                    "value set `{key}`: {} value(s): {}",
                    schema.values[key].len(),
                    join_names(&schema.values[key])
                ),
            );
        }
        if let Some(key) = find_key(schema.complex_enums.keys(), name) {
            found = true;
            for def in &schema.complex_enums[key] {
                render::line(
                    out,
                    format!(
                        "complex enum `{key}`: path {}, start_from_root {}, source {}:{}",
                        def.path,
                        def.start_from_root,
                        def.loc.file,
                        def.loc.span.start()
                    ),
                );
            }
        }
        if let Some(key) = find_key(schema.modifiers.keys(), name) {
            found = true;
            let def = &schema.modifiers[key];
            render::line(
                out,
                format!(
                    "modifier `{key}`: category {}, scopes [{}], source {}:{}",
                    def.category,
                    join_names(&def.scopes),
                    def.loc.file,
                    def.loc.span.start()
                ),
            );
        }
        if !found {
            let _ = writeln!(err, "error: `{}` is not in the schema", self.name);
            return Ok(1);
        }
        Ok(0)
    }
}
