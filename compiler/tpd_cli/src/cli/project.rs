//! Options shared by project-loading commands.

use std::path::PathBuf;

use clap::Args;
use tpd_project::ProjectRequest;

use crate::error::CliError;

/// Options shared by project-loading commands.
#[derive(Debug, Clone, Default, Args)]
pub struct ProjectArgs {
    /// Game root (auto-discovered when omitted).
    #[arg(long)]
    pub game: Option<PathBuf>,
    /// Mod directory or `.mod` descriptor; repeatable in load order.
    #[arg(long = "mod")]
    pub mods: Vec<PathBuf>,
    /// Also load mods enabled in `dlc_load.json`.
    #[arg(long)]
    pub enabled: bool,
    /// Pre-generated schema JSON.
    #[arg(long)]
    pub schema: Option<PathBuf>,
    /// CWTools `Config/` directory, used when `--schema` is absent.
    #[arg(long)]
    pub config: Option<PathBuf>,
    /// CWTools pin file used with `--config`.
    #[arg(long)]
    pub lock: Option<PathBuf>,
    /// Ignore and do not write cache entries.
    #[arg(long)]
    pub no_cache: bool,
}

impl ProjectArgs {
    /// Builds the project request.
    #[must_use]
    pub fn request(&self) -> ProjectRequest {
        ProjectRequest {
            game_dir: self.game.clone(),
            mod_paths: self.mods.clone(),
            load_enabled_mods: self.enabled,
            documents_dir: None,
        }
    }

    /// Ensures a schema source was provided.
    ///
    /// # Errors
    ///
    /// Returns a usage error when neither `--schema` nor `--config` is set.
    pub fn require_schema_source(&self) -> Result<(), CliError> {
        if self.schema.is_none() && self.config.is_none() {
            return Err(CliError::usage(
                "this command requires `--schema <FILE>` or `--config <DIR>`",
            ));
        }
        Ok(())
    }
}
