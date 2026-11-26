//! Project model: game/mod discovery, load order, overlay resolution and worlds.
//!
//! A [`Project`] answers *which files form a project*, *which layer provides each file*
//! and *which launcher configuration is being analysed*. The overlay is computed once when
//! the project is built; later analysis stages borrow it instead of rebuilding file lists.
//!
//! Worlds and their guard algebra live in [`world`]: game rules, DLCs, mods and the game
//! version become dimensions, and a DNF condition type lets the checker reason about
//! availability without enumerating configurations.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

pub mod descriptor;
pub mod error;
pub mod overlay;
pub mod project;
pub mod reader;
pub mod steam;
pub mod world;

pub use descriptor::{DescriptorError, ModDescriptor};
pub use error::ProjectError;
pub use overlay::{EffectiveFile, FileKind, FileTable, Layer, LayerId, LayerKind, Overlay};
pub use project::{
    LoadedMod, Project, ProjectRequest, WorldConfig, load_project, load_project_with_env,
};
pub use reader::{FileReader, RealFiles};
pub use steam::{
    DlcLoad, Environment, GameInstall, MapEnvironment, ProcessEnvironment, discover_game_install,
    discover_steam_libraries, discover_steam_roots, documents_hoi4_dir, game_install_from_dir,
    parse_library_folders, read_dlc_load,
};
pub use world::{Clause, Condition, Dimension, DimensionKind, Literal, WorldSpace};
