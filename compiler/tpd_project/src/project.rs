//! Project loading: game plus ordered mods plus the launcher world configuration.

use std::path::{Path, PathBuf};

use tpd_span::Name;

use crate::descriptor::ModDescriptor;
use crate::error::ProjectError;
use crate::overlay::{FileTable, Layer, LayerId, LayerKind, Overlay};
use crate::steam::{self, DlcLoad, Environment, GameInstall, ProcessEnvironment, read_dlc_load};

/// A mod loaded into the project.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct LoadedMod {
    /// Parsed descriptor.
    pub descriptor: ModDescriptor,
    /// Root directory whose files are layered over the game.
    pub root: PathBuf,
}

impl LoadedMod {
    /// `mod:<name>` label used in diagnostics and index locations.
    #[must_use]
    pub fn label(&self) -> Name {
        Name::new(format!("mod:{}", self.descriptor.name))
    }
}

/// Closed world configuration for one analysis run.
#[derive(Debug, Clone, Default, Eq, PartialEq)]
pub struct WorldConfig {
    /// Game version detected from the install.
    pub game_version: Option<Name>,
    /// Enabled mods, in load order.
    pub enabled_mods: Vec<Name>,
    /// DLCs disabled in the launcher.
    pub disabled_dlcs: Vec<Name>,
}

/// A loaded project: game install, ordered mods, effective overlay and world configuration.
#[derive(Debug, Clone)]
pub struct Project {
    /// Game installation.
    pub game: GameInstall,
    /// Mods in load order.
    pub mods: Vec<LoadedMod>,
    /// Effective file overlay.
    pub overlay: Overlay,
    /// World configuration.
    pub world: WorldConfig,
    /// Documents folder, when discovered.
    pub documents_dir: Option<PathBuf>,
    /// Non-fatal problems found while loading (missing mods, bad descriptors, ...).
    pub warnings: Vec<Name>,
}

impl Project {
    /// Effective project files with stable handles.
    #[must_use]
    pub fn files(&self) -> &FileTable {
        self.overlay.files()
    }

    /// Labels of all overlay layers, indexed by [`crate::EffectiveFile::layer`].
    ///
    /// Transitional helper; prefer [`FileTable`] handle lookups.
    #[must_use]
    pub fn layer_labels(&self) -> Vec<&Name> {
        self.overlay
            .layers()
            .iter()
            .map(|layer| &layer.label)
            .collect()
    }

    /// Label of one layer.
    #[must_use]
    pub fn layer_label(&self, layer: LayerId) -> Option<&Name> {
        self.overlay.layer_label(layer)
    }

    /// Kind of one layer.
    #[must_use]
    pub fn layer_kind(&self, layer: LayerId) -> Option<LayerKind> {
        self.overlay.layer_kind(layer)
    }
}

/// Inputs for [`load_project`].
#[derive(Debug, Clone, Default)]
pub struct ProjectRequest {
    /// Explicit game root; auto-discovered when `None`.
    pub game_dir: Option<PathBuf>,
    /// Explicit mod directories or `.mod` descriptor files, in load order.
    pub mod_paths: Vec<PathBuf>,
    /// Also load mods enabled in `dlc_load.json`, appended after explicit mods.
    pub load_enabled_mods: bool,
    /// Override for the Documents folder.
    pub documents_dir: Option<PathBuf>,
}

/// Loads a project using the process environment.
///
/// # Errors
///
/// Fails when the game install cannot be located. Mod problems are recorded in
/// [`Project::warnings`] instead of aborting the load.
pub fn load_project(request: &ProjectRequest) -> Result<Project, ProjectError> {
    load_project_with_env(request, &ProcessEnvironment)
}

/// Loads a project using an injected environment, for tests and embedding.
///
/// # Errors
///
/// Fails when the game install cannot be located.
pub fn load_project_with_env(
    request: &ProjectRequest,
    environment: &dyn Environment,
) -> Result<Project, ProjectError> {
    let game = match &request.game_dir {
        Some(dir) => steam::game_install_from_dir(dir)?,
        None => steam::discover_game_install(environment).ok_or(ProjectError::GameNotFound)?,
    };
    let documents_dir = request
        .documents_dir
        .clone()
        .or_else(|| steam::documents_hoi4_dir(environment));
    let dlc_load = read_dlc_load(documents_dir.as_deref());

    let mut mods: Vec<LoadedMod> = Vec::new();
    let mut warnings: Vec<Name> = Vec::new();
    for path in &request.mod_paths {
        match load_mod_from_path(path, &game, documents_dir.as_deref()) {
            Ok(loaded) => push_unique_mod(&mut mods, loaded),
            Err(error) => warnings.push(Name::new(format!(
                "skipping mod {}: {error}",
                path.display()
            ))),
        }
    }

    if request.load_enabled_mods {
        if let Some(documents) = documents_dir.as_deref() {
            for entry in &dlc_load.enabled_mods {
                let descriptor_path = documents.join(entry);
                match load_mod_from_path(&descriptor_path, &game, Some(documents)) {
                    Ok(loaded) => push_unique_mod(&mut mods, loaded),
                    Err(error) => warnings.push(Name::new(format!(
                        "skipping enabled mod {}: {error}",
                        descriptor_path.display()
                    ))),
                }
            }
        } else {
            warnings.push(Name::new(
                "cannot load enabled mods: documents folder not found",
            ));
        }
    }

    finish(game, mods, warnings, documents_dir, &dlc_load)
}

fn finish(
    game: GameInstall,
    mut mods: Vec<LoadedMod>,
    mut warnings: Vec<Name>,
    documents_dir: Option<PathBuf>,
    dlc_load: &DlcLoad,
) -> Result<Project, ProjectError> {
    sort_mods_by_dependencies(&mut mods, &mut warnings);
    let mut layers = Vec::with_capacity(mods.len().saturating_add(1));
    let version = game.version.as_ref().map_or_else(
        || Name::new("game"),
        |version| Name::new(format!("game {version}")),
    );
    layers.push(Layer::new(
        LayerKind::Game,
        game.root.clone(),
        Vec::new(),
        version,
    ));
    layers.extend(dlc_layers(&game));
    for module in &mods {
        layers.push(Layer::new(
            LayerKind::Mod,
            module.root.clone(),
            module.descriptor.replace_paths.clone(),
            module.label(),
        ));
    }
    let overlay = Overlay::new(layers);
    let world = WorldConfig {
        game_version: game.version.clone(),
        enabled_mods: mods
            .iter()
            .map(|module| module.descriptor.name.clone())
            .collect(),
        disabled_dlcs: dlc_load.disabled_dlcs.iter().map(Name::new).collect(),
    };
    Ok(Project {
        game,
        mods,
        overlay,
        world,
        documents_dir,
        warnings,
    })
}

/// DLC content directories shipped inside the game install.
///
/// The game mounts `dlc/<id>/` and `integrated_dlc/<id>/` as additional content roots; the
/// launcher decides which installed DLCs are enabled, but the files are always present.
/// Mounting them keeps DLC-provided sprites, localisation and script visible to the checker
/// instead of reporting them as undefined.
fn dlc_layers(game: &GameInstall) -> Vec<Layer> {
    const DLC_DIRECTORIES: &[&str] = &["dlc", "integrated_dlc"];
    let mut layers = Vec::new();
    for directory in DLC_DIRECTORIES {
        let Ok(entries) = std::fs::read_dir(game.root.join(directory)) else {
            continue;
        };
        let mut roots: Vec<PathBuf> = entries
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| path.is_dir())
            .collect();
        roots.sort();
        for root in roots {
            let Some(name) = root
                .file_name()
                .and_then(|name| name.to_str())
                .map(str::to_owned)
            else {
                continue;
            };
            layers.push(Layer::new(
                LayerKind::Dlc,
                root,
                Vec::new(),
                Name::new(format!("dlc:{name}")),
            ));
        }
    }
    layers
}

fn load_mod_from_path(
    path: &Path,
    game: &GameInstall,
    documents_dir: Option<&Path>,
) -> Result<LoadedMod, ProjectError> {
    if path.is_dir() {
        let descriptor_path = path.join("descriptor.mod");
        let descriptor = if descriptor_path.is_file() {
            ModDescriptor::from_file(&descriptor_path)?
        } else {
            ModDescriptor {
                name: path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .map_or_else(|| Name::new("unnamed mod"), Name::new),
                source: descriptor_path,
                ..ModDescriptor::default()
            }
        };
        return Ok(LoadedMod {
            descriptor,
            root: path.to_path_buf(),
        });
    }

    if path.is_file() {
        let descriptor = ModDescriptor::from_file(path)?;
        let root = resolve_mod_root(&descriptor, game, documents_dir)?;
        return Ok(LoadedMod { descriptor, root });
    }

    Err(ProjectError::ModPathMissing {
        path: path.to_path_buf(),
    })
}

fn resolve_mod_root(
    descriptor: &ModDescriptor,
    game: &GameInstall,
    documents_dir: Option<&Path>,
) -> Result<PathBuf, ProjectError> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(declared) = &descriptor.path {
        if declared.is_absolute() {
            candidates.push(declared.clone());
        } else {
            if let Some(documents) = documents_dir {
                candidates.push(documents.join(declared));
            }
            candidates.push(game.root.join(declared));
            if let Some(steam_apps) = &game.steam_apps {
                candidates.push(steam_apps.join(declared));
            }
        }
    }
    if let (Some(remote_id), Some(workshop)) = (&descriptor.remote_file_id, &game.workshop_content)
    {
        candidates.push(workshop.join(remote_id.as_str()));
    }
    if let Some(parent) = descriptor.source.parent() {
        candidates.push(parent.to_path_buf());
    }
    candidates
        .into_iter()
        .find(|candidate| looks_like_mod_root(candidate))
        .ok_or_else(|| ProjectError::ModRootNotFound {
            path: descriptor.source.clone(),
        })
}

fn looks_like_mod_root(path: &Path) -> bool {
    if !path.is_dir() {
        return false;
    }
    path.join("common").is_dir()
        || path.join("events").is_dir()
        || path.join("history").is_dir()
        || path.join("localisation").is_dir()
        || path.join("interface").is_dir()
        || path.join("descriptor.mod").is_file()
}

/// Sorts mods so declared dependencies load before dependents, preserving input order
/// between unrelated mods. Missing dependencies are ignored with a warning; cycles fall
/// back to the remaining input order.
fn sort_mods_by_dependencies(mods: &mut Vec<LoadedMod>, warnings: &mut Vec<Name>) {
    let names: std::collections::HashMap<Name, usize> = mods
        .iter()
        .enumerate()
        .map(|(index, module)| (module.descriptor.name.clone(), index))
        .collect();
    for module in mods.iter() {
        for dependency in &module.descriptor.dependencies {
            if !names.contains_key(dependency) {
                warnings.push(Name::new(format!(
                    "mod `{}` depends on `{dependency}`, which is not loaded",
                    module.descriptor.name
                )));
            }
        }
    }
    let count = mods.len();
    let mut placed = vec![false; count];
    let mut order: Vec<usize> = Vec::with_capacity(count);
    while order.len() < count {
        let mut progressed = false;
        for index in 0..count {
            if placed[index] {
                continue;
            }
            let ready = mods[index]
                .descriptor
                .dependencies
                .iter()
                .all(|dependency| {
                    names
                        .get(dependency)
                        .is_none_or(|dependency_index| placed[*dependency_index])
                });
            if ready {
                placed[index] = true;
                order.push(index);
                progressed = true;
            }
        }
        if !progressed {
            warnings.push(Name::new(
                "mod dependency cycle detected; keeping remaining input order",
            ));
            for (index, placed) in placed.iter().enumerate() {
                if !placed {
                    order.push(index);
                }
            }
            break;
        }
    }
    let original = std::mem::take(mods);
    let mut slots: Vec<Option<LoadedMod>> = original.into_iter().map(Some).collect();
    *mods = order
        .into_iter()
        .filter_map(|index| slots.get_mut(index).and_then(Option::take))
        .collect();
}

fn push_unique_mod(mods: &mut Vec<LoadedMod>, loaded: LoadedMod) {
    if mods.iter().any(|module| module.root == loaded.root) {
        return;
    }
    mods.push(loaded);
}
