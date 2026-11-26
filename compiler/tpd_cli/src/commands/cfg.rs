//! `cfg` command.

use std::collections::HashSet;
use std::io::Write;

use tpd_analysis::build_cfg;
use tpd_hir::{Context as HirContext, Lowerer};
use tpd_span::Name;
use tpd_syntax::{AstNode, SourceFile, parse_pdx};

use super::Command;
use crate::cache::Cache;
use crate::cli::{CfgArgs, CfgFormat};
use crate::context;
use crate::error::CliError;
use crate::render;

impl Command for CfgArgs {
    fn run(&self, out: &mut dyn Write, err: &mut dyn Write) -> Result<i32, CliError> {
        self.project.require_schema_source()?;
        let cache = Cache::discover(self.project.no_cache);
        let project = context::load_project(&self.project, err)?;
        let schema = context::load_schema(&self.project, &cache)?;
        let index = context::build_index(&project, &schema, &cache)?;
        let locations = index
            .symbols_of("scripted_effect")
            .and_then(|effects| effects.get(self.effect.as_str()));
        let Some(locations) = locations else {
            let _ = writeln!(err, "error: scripted effect `{}` not found", self.effect);
            return Ok(1);
        };
        let Some(location) = locations.first() else {
            let _ = writeln!(
                err,
                "error: scripted effect `{}` has no location",
                self.effect
            );
            return Ok(1);
        };
        let location_site = location.site;
        let Some(entry) = project.files().get(location_site.file) else {
            let _ = writeln!(
                err,
                "error: file for scripted effect `{}` is not in the project",
                self.effect
            );
            return Ok(1);
        };
        let bytes = context::read_bytes(&entry.path)?;
        let parse = parse_pdx(&bytes);
        let blocks = parse.syntax();
        let Some(source) = SourceFile::cast(blocks) else {
            let _ = writeln!(err, "error: cannot parse `{}`", entry.relative);
            return Ok(1);
        };
        let effects: HashSet<Name> = index
            .symbols_of("scripted_effect")
            .map(|definitions| definitions.keys().cloned().collect())
            .unwrap_or_default();
        let triggers: HashSet<Name> = index
            .symbols_of("scripted_trigger")
            .map(|definitions| definitions.keys().cloned().collect())
            .unwrap_or_default();
        let mut starts: HashSet<u32> = HashSet::new();
        for definitions in index.symbols.values() {
            for locations in definitions.values() {
                for location in locations {
                    if location.site.file == location_site.file {
                        starts.insert(location.site.span.start());
                    }
                }
            }
        }
        let lowerer = Lowerer::new(&schema, &effects, &triggers);
        let hir = lowerer.lower_source(&source, HirContext::Effect, &starts);
        let block = hir
            .statement(&self.effect)
            .and_then(|statement| statement.block_id());
        let Some(block) = block else {
            let _ = writeln!(err, "error: `{}` has no effect body", self.effect);
            return Ok(1);
        };
        let graph = build_cfg(&hir, block, parse.text());
        let unreachable = graph.unreachable_blocks();
        let rendered = match self.format {
            CfgFormat::Dot => graph.to_dot(),
            CfgFormat::Json => graph.to_json_pretty()?,
        };
        match &self.out {
            Some(path) => {
                context::write_text(path, &rendered)?;
                render::line(
                    out,
                    format!(
                        "wrote {} ({} blocks, {} edges, {} unreachable)",
                        path.display(),
                        graph.block_count(),
                        graph.edge_count(),
                        unreachable.len()
                    ),
                );
            }
            None => {
                let _ = write!(out, "{rendered}");
            }
        }
        Ok(0)
    }
}
