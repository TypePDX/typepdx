//! File overlay: game layer, then mods in load order, with `replace_path` semantics.
//!
//! Clausewitz loads mod files over game files by path. A mod's `replace_path` removes all
//! earlier files under that directory, whether or not the mod provides replacements.
//!
//! The effective file list is computed once when the overlay is built and exposed as a
//! [`FileTable`]: every file gets a stable [`FileId`] in project-relative path order, and
//! later stages pass those handles instead of cloning paths and layer labels into their
//! results.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use tpd_span::{FileId, Name};
use walkdir::WalkDir;

/// Directory names that are never part of a game or mod layer.
const EXCLUDED_DIRS: &[&str] = &[
    ".git",
    "target",
    "reference",
    ".typepdx",
    "node_modules",
    "steamapps",
];

/// Index of one overlay layer.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub struct LayerId(u32);

impl LayerId {
    /// Creates a layer handle from its index.
    #[must_use]
    pub const fn new(index: u32) -> Self {
        Self(index)
    }

    /// Layer index in the overlay.
    #[must_use]
    pub const fn index(self) -> u32 {
        self.0
    }
}

/// What an overlay layer provides.
///
/// Layer kind replaces string prefixes such as `mod:` in analysis filters; the human-readable
/// [`Layer::label`] remains for diagnostics and reports.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum LayerKind {
    /// Base game directory.
    Game,
    /// A DLC mounted from `dlc/` or `integrated_dlc/`.
    Dlc,
    /// A user mod.
    Mod,
}

/// One overlay layer: the game itself, a DLC or one mod.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct Layer {
    /// What the layer provides.
    pub kind: LayerKind,
    /// Layer root directory.
    pub root: PathBuf,
    /// Directories replaced wholesale by this layer (`replace_path`).
    pub replace_paths: Vec<Name>,
    /// Human-readable label (`game 1.20.0.0`, `mod:The Fire Rises`).
    pub label: Name,
}

impl Layer {
    /// Creates a layer.
    #[must_use]
    pub fn new(
        kind: LayerKind,
        root: PathBuf,
        replace_paths: Vec<Name>,
        label: impl Into<Name>,
    ) -> Self {
        Self {
            kind,
            root,
            replace_paths,
            label: label.into(),
        }
    }
}

/// A file visible in the effective project file set.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct EffectiveFile {
    /// Stable handle assigned by the file table.
    pub id: FileId,
    /// Project-relative path with forward slashes.
    pub relative: Name,
    /// Absolute path on disk.
    pub path: PathBuf,
    /// Layer that provides the file.
    pub layer: LayerId,
    /// File family derived from the relative path.
    pub kind: FileKind,
}

/// Family of an effective file, derived from its project-relative path.
///
/// The kind is computed once when the file table is built; consumers no longer re-check
/// extensions or directory prefixes per stage.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub enum FileKind {
    /// PDX script (`.txt`) outside localisation.
    PdxScript,
    /// CWTools config (`.cwt`).
    Cwt,
    /// Localisation table (`.yml`, `.yaml`, or `.txt` under `localisation/`).
    Localisation,
    /// GFX sprite table (`.gfx`).
    Gfx,
    /// Mod descriptor (`descriptor.mod`).
    Descriptor,
    /// TypePDX source (`.tpd`).
    Tpd,
    /// Any other file.
    Other,
}

impl FileKind {
    /// Classifies a project-relative path with forward slashes.
    #[must_use]
    pub fn classify(relative: &str) -> Self {
        if relative.ends_with(".cwt") {
            Self::Cwt
        } else if relative.ends_with(".gfx") {
            Self::Gfx
        } else if relative.starts_with("localisation/")
            && (relative.ends_with(".yml")
                || relative.ends_with(".yaml")
                || relative.ends_with(".txt"))
        {
            Self::Localisation
        } else if relative == "descriptor.mod" || relative.ends_with("/descriptor.mod") {
            Self::Descriptor
        } else if relative.ends_with(".tpd") {
            Self::Tpd
        } else if relative.ends_with(".txt") {
            Self::PdxScript
        } else {
            Self::Other
        }
    }

    /// True for PDX script files.
    #[must_use]
    pub const fn is_script(self) -> bool {
        matches!(self, Self::PdxScript)
    }
}

/// Effective files with stable handles, sorted by project-relative path.
#[derive(Debug, Clone, Default)]
pub struct FileTable {
    files: Vec<EffectiveFile>,
    index: HashMap<Name, FileId>,
}

impl FileTable {
    /// Builds a table, assigning file handles in sorted path order.
    fn build(mut files: Vec<(Name, PathBuf, LayerId)>) -> Self {
        files.sort_by(|left, right| left.0.as_str().cmp(right.0.as_str()));
        let mut entries = Vec::with_capacity(files.len());
        let mut index = HashMap::with_capacity(files.len());
        for (position, (relative, path, layer)) in files.into_iter().enumerate() {
            let id = FileId::new(u32::try_from(position).unwrap_or(u32::MAX));
            let kind = FileKind::classify(relative.as_str());
            index.insert(relative.clone(), id);
            entries.push(EffectiveFile {
                id,
                relative,
                path,
                layer,
                kind,
            });
        }
        Self {
            files: entries,
            index,
        }
    }

    /// Files in project-relative path order.
    #[must_use]
    pub fn files(&self) -> &[EffectiveFile] {
        &self.files
    }

    /// Number of effective files.
    #[must_use]
    pub fn len(&self) -> usize {
        self.files.len()
    }

    /// True when the table has no files.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    /// Looks up a file by handle.
    #[must_use]
    pub fn get(&self, id: FileId) -> Option<&EffectiveFile> {
        self.files.get(usize::try_from(id.index()).ok()?)
    }

    /// Looks up a file handle by project-relative path.
    #[must_use]
    pub fn id(&self, relative: &str) -> Option<FileId> {
        self.index.get(relative).copied()
    }

    /// Files of one kind.
    pub fn of_kind(&self, kind: FileKind) -> impl Iterator<Item = &EffectiveFile> {
        self.files.iter().filter(move |file| file.kind == kind)
    }
}

/// Ordered overlay of game and mod layers.
#[derive(Debug, Clone, Default)]
pub struct Overlay {
    layers: Vec<Layer>,
    files: FileTable,
}

impl Overlay {
    /// Builds an overlay from layers; the first layer is the base game, the last has the
    /// highest priority.
    #[must_use]
    pub fn new(layers: Vec<Layer>) -> Self {
        let files = build_files(&layers);
        Self { layers, files }
    }

    /// Layers in load order.
    #[must_use]
    pub fn layers(&self) -> &[Layer] {
        &self.layers
    }

    /// Label of one layer.
    #[must_use]
    pub fn layer_label(&self, id: LayerId) -> Option<&Name> {
        self.layers
            .get(usize::try_from(id.index()).ok()?)
            .map(|layer| &layer.label)
    }

    /// Kind of one layer.
    #[must_use]
    pub fn layer_kind(&self, id: LayerId) -> Option<LayerKind> {
        self.layers
            .get(usize::try_from(id.index()).ok()?)
            .map(|layer| layer.kind)
    }

    /// Effective file table.
    #[must_use]
    pub fn files(&self) -> &FileTable {
        &self.files
    }

    /// Effective files, sorted by project-relative path.
    ///
    /// Transitional alias for [`Overlay::files`]; removed once every stage takes file handles.
    #[must_use]
    pub fn effective_files(&self) -> &[EffectiveFile] {
        self.files.files()
    }

    /// True when there are no layers.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.layers.is_empty()
    }
}

fn build_files(layers: &[Layer]) -> FileTable {
    let mut visible: HashMap<Name, (PathBuf, LayerId)> = HashMap::new();
    for (index, layer) in layers.iter().enumerate() {
        let layer_id = LayerId::new(u32::try_from(index).unwrap_or(u32::MAX));
        for replace_path in &layer.replace_paths {
            let prefix = normalize(replace_path.as_str());
            if prefix.is_empty() {
                continue;
            }
            let prefix_with_slash = format!("{prefix}/");
            visible.retain(|relative, _| {
                let path = relative.as_str();
                path != prefix.as_str() && !path.starts_with(&prefix_with_slash)
            });
        }
        for path in walk_layer(&layer.root) {
            let Ok(relative) = path.strip_prefix(&layer.root) else {
                continue;
            };
            if let Some(name) = relative_name(relative) {
                visible.insert(name, (path, layer_id));
            }
        }
    }
    let files: Vec<(Name, PathBuf, LayerId)> = visible
        .into_iter()
        .map(|(relative, (path, layer))| (relative, path, layer))
        .collect();
    FileTable::build(files)
}

fn walk_layer(root: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let walker = WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_entry(|entry| {
            if entry.depth() == 0 || !entry.file_type().is_dir() {
                return true;
            }
            entry
                .file_name()
                .to_str()
                .is_none_or(|name| !EXCLUDED_DIRS.contains(&name))
        });
    for entry in walker.filter_map(Result::ok) {
        if entry.file_type().is_file() {
            files.push(entry.into_path());
        }
    }
    files
}

fn relative_name(path: &Path) -> Option<Name> {
    let text = path.to_string_lossy().replace('\\', "/");
    let trimmed = text.trim_matches('/');
    (!trimmed.is_empty()).then(|| Name::new(trimmed))
}

/// Normalizes a `replace_path` value into a project-relative prefix.
fn normalize(path: &str) -> String {
    path.replace('\\', "/").trim_matches('/').to_owned()
}
