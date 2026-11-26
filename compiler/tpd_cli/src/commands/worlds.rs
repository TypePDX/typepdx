//! `worlds` command.

use std::io::Write;

use tpd_project::WorldSpace;
use tpd_span::Name;

use super::Command;
use crate::cache::Cache;
use crate::cli::WorldsArgs;
use crate::context;
use crate::error::CliError;
use crate::render;

impl Command for WorldsArgs {
    fn run(&self, out: &mut dyn Write, err: &mut dyn Write) -> Result<i32, CliError> {
        self.project.require_schema_source()?;
        let cache = Cache::discover(self.project.no_cache);
        let project = context::load_project(&self.project, err)?;
        let schema = context::load_schema(&self.project, &cache)?;
        let world = WorldSpace::from_project(&project, &schema)?;
        render::line(
            out,
            format!(
                "{} dimensions ({} dynamic, {} static), {} configurations",
                world.dimensions.len(),
                world.dynamic_count(),
                world.dimensions.len().saturating_sub(world.dynamic_count()),
                world.world_count()
            ),
        );
        let dynamic: Vec<&tpd_project::Dimension> = world
            .dimensions
            .values()
            .filter(|dimension| dimension.kind == tpd_project::DimensionKind::Dynamic)
            .collect();
        for dimension in dynamic.iter().take(self.limit_or_all()) {
            render::line(
                out,
                format!(
                    "rule {}: default {:?}, options {:?}, required DLC {:?}",
                    dimension.id,
                    dimension.default.as_ref().map(Name::as_str),
                    dimension
                        .values
                        .iter()
                        .map(Name::as_str)
                        .collect::<Vec<_>>(),
                    dimension.required_dlc.as_ref().map(Name::as_str)
                ),
            );
        }
        let static_dimensions: Vec<&str> = world
            .dimensions
            .values()
            .filter(|dimension| dimension.kind == tpd_project::DimensionKind::Static)
            .map(|dimension| dimension.id.as_str())
            .collect();
        render::line(
            out,
            format!("static dimensions: {}", static_dimensions.len()),
        );
        for id in static_dimensions.iter().take(self.limit_or_all()) {
            render::line(out, format!("  {id}"));
        }
        Ok(0)
    }
}

impl WorldsArgs {
    fn limit_or_all(&self) -> usize {
        if self.limit == 0 {
            usize::MAX
        } else {
            self.limit
        }
    }
}
