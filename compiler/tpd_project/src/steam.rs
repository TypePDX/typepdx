//! Steam, game-install and Documents discovery.
//!
//! Discovery is intentionally conservative: explicit environment overrides first, then the
//! conventional Steam locations, then libraries listed in `steamapps/libraryfolders.vdf`.
//! Environment access goes through [`Environment`] so tests can inject values instead of
//! mutating process state.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use tpd_span::Name;

use crate::error::ProjectError;

/// Hearts of Iron IV app id on Steam.
pub const HOI4_STEAM_APP_ID: &str = "394360";

/// Read-only view of environment variables used during discovery.
pub trait Environment {
    /// Returns a variable value when set and valid Unicode.
    fn get(&self, name: &str) -> Option<String>;
}

/// The real process environment.
#[derive(Debug, Clone, Copy, Default)]
pub struct ProcessEnvironment;

impl Environment for ProcessEnvironment {
    fn get(&self, name: &str) -> Option<String> {
        std::env::var(name).ok()
    }
}

/// Deterministic environment used by tests.
#[derive(Debug, Clone, Default)]
pub struct MapEnvironment {
    values: BTreeMap<String, String>,
}

impl MapEnvironment {
    /// Empty environment.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets one variable.
    #[must_use]
    pub fn with(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.values.insert(name.into(), value.into());
        self
    }
}

impl Environment for MapEnvironment {
    fn get(&self, name: &str) -> Option<String> {
        self.values.get(name).cloned()
    }
}

/// A discovered or explicitly provided game installation.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct GameInstall {
    /// Game root (contains `common/`, `events/`, `hoi4.exe`, ...).
    pub root: PathBuf,
    /// Version from `launcher-settings.json`.
    pub version: Option<Name>,
    /// `steamapps/` directory containing the game, when discoverable.
    pub steam_apps: Option<PathBuf>,
    /// `steamapps/workshop/content/394360`, when it exists.
    pub workshop_content: Option<PathBuf>,
}

/// Discovers the game install through environment overrides and Steam libraries.
#[must_use]
pub fn discover_game_install(environment: &dyn Environment) -> Option<GameInstall> {
    if let Some(explicit) = environment
        .get("HOI4_DIR")
        .and_then(|path| game_install_from_dir(Path::new(&path)).ok())
    {
        return Some(explicit);
    }
    for library in discover_steam_libraries(environment) {
        let root = library
            .join("steamapps")
            .join("common")
            .join("Hearts of Iron IV");
        if is_game_root(&root) {
            return Some(install_from_root(&root));
        }
    }
    None
}

/// Builds a [`GameInstall`] from an explicit root.
///
/// # Errors
///
/// Fails when the directory does not look like a Hearts of Iron IV install.
pub fn game_install_from_dir(root: &Path) -> Result<GameInstall, ProjectError> {
    if !is_game_root(root) {
        return Err(ProjectError::InvalidGameRoot {
            path: root.to_path_buf(),
        });
    }
    Ok(install_from_root(root))
}

fn is_game_root(root: &Path) -> bool {
    root.join("common").is_dir() && root.join("events").is_dir()
}

fn install_from_root(root: &Path) -> GameInstall {
    let steam_apps = root
        .ancestors()
        .find(|ancestor| ancestor.file_name().is_some_and(|name| name == "steamapps"))
        .map(Path::to_path_buf);
    let workshop_content = steam_apps
        .as_ref()
        .map(|apps| {
            apps.join("workshop")
                .join("content")
                .join(HOI4_STEAM_APP_ID)
        })
        .filter(|path| path.is_dir());
    GameInstall {
        root: root.to_path_buf(),
        version: read_game_version(root),
        steam_apps,
        workshop_content,
    }
}

fn read_game_version(root: &Path) -> Option<Name> {
    let text = std::fs::read_to_string(root.join("launcher-settings.json")).ok()?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    value
        .get("rawVersion")
        .and_then(serde_json::Value::as_str)
        .or_else(|| value.get("version").and_then(serde_json::Value::as_str))
        .map(Name::new)
}

/// Candidate Steam root directories from the environment and conventional paths.
#[must_use]
pub fn discover_steam_roots(environment: &dyn Environment) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(explicit) = environment.get("STEAM_ROOT") {
        roots.push(PathBuf::from(explicit));
    }
    for variable in ["ProgramFiles(x86)", "ProgramFiles"] {
        if let Some(base) = environment.get(variable) {
            roots.push(PathBuf::from(base).join("Steam"));
        }
    }
    roots.push(PathBuf::from(r"C:\Program Files (x86)\Steam"));
    roots.push(PathBuf::from(r"C:\Program Files\Steam"));
    roots.push(PathBuf::from("/usr/share/steam"));
    roots.push(PathBuf::from("/.steam"));
    dedup(roots)
}

/// Steam library roots (each expects a `steamapps/` child), including `libraryfolders.vdf`.
#[must_use]
pub fn discover_steam_libraries(environment: &dyn Environment) -> Vec<PathBuf> {
    let mut libraries = discover_steam_roots(environment);
    let base_roots = libraries.clone();
    for root in base_roots {
        let vdf = root.join("steamapps").join("libraryfolders.vdf");
        if let Ok(text) = std::fs::read_to_string(&vdf) {
            libraries.extend(parse_library_folders(&text));
        }
    }
    dedup(libraries)
        .into_iter()
        .filter(|root| root.join("steamapps").is_dir())
        .collect()
}

fn dedup(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut unique = Vec::new();
    for path in paths {
        if !unique.contains(&path) {
            unique.push(path);
        }
    }
    unique
}

/// Parses library paths from Steam's `libraryfolders.vdf` (old and new formats).
#[must_use]
pub fn parse_library_folders(text: &str) -> Vec<PathBuf> {
    let tokens = vdf_tokens(text);
    let mut paths = Vec::new();
    let mut index = 0;
    while index < tokens.len() {
        let token = &tokens[index];
        if token == "path" {
            if let Some(value) = tokens.get(index + 1)
                && looks_like_absolute_path(value)
            {
                paths.push(PathBuf::from(value));
                index += 2;
                continue;
            }
        } else if looks_like_absolute_path(token) {
            paths.push(PathBuf::from(token));
        }
        index += 1;
    }
    dedup(paths)
}

fn looks_like_absolute_path(value: &str) -> bool {
    if value.is_empty() || value == "path" || value == "libraryfolders" {
        return false;
    }
    let bytes = value.as_bytes();
    value.starts_with('/')
        || value.starts_with("\\\\")
        || (bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':')
}

fn vdf_tokens(text: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut characters = text.chars().peekable();
    while let Some(character) = characters.peek().copied() {
        if character.is_whitespace() {
            characters.next();
            continue;
        }
        if character == '{' || character == '}' {
            tokens.push(character.to_string());
            characters.next();
            continue;
        }
        if character == '"' {
            characters.next();
            let mut value = String::new();
            while let Some(next) = characters.next() {
                match next {
                    '\\' => {
                        if let Some(escaped) = characters.next() {
                            value.push(escaped);
                        }
                    }
                    '"' => break,
                    other => value.push(other),
                }
            }
            tokens.push(value);
            continue;
        }
        let mut value = String::new();
        while let Some(next) = characters.peek().copied() {
            if next.is_whitespace() || next == '{' || next == '}' || next == '"' {
                break;
            }
            value.push(next);
            characters.next();
        }
        tokens.push(value);
    }
    tokens
}

/// `%USERPROFILE%/Documents/Paradox Interactive/Hearts of Iron IV` (or OneDrive/HOME).
#[must_use]
pub fn documents_hoi4_dir(environment: &dyn Environment) -> Option<PathBuf> {
    if let Some(explicit) = environment.get("HOI4_DOCUMENTS_DIR") {
        let path = PathBuf::from(explicit);
        if path.is_dir() {
            return Some(path);
        }
    }
    let mut candidates = Vec::new();
    for variable in ["USERPROFILE", "ONEDRIVE"] {
        if let Some(base) = environment.get(variable) {
            candidates.push(
                PathBuf::from(base)
                    .join("Documents")
                    .join("Paradox Interactive")
                    .join("Hearts of Iron IV"),
            );
        }
    }
    if let Some(home) = environment.get("HOME") {
        candidates.push(
            PathBuf::from(home)
                .join("Documents")
                .join("Paradox Interactive")
                .join("Hearts of Iron IV"),
        );
    }
    candidates.into_iter().find(|path| path.is_dir())
}

/// Launcher state read from `dlc_load.json`.
#[derive(Debug, Clone, Default, Eq, PartialEq, Deserialize)]
pub struct DlcLoad {
    /// Enabled mod files, relative to the Documents directory (`mod/ugc_123.mod`).
    #[serde(default)]
    pub enabled_mods: Vec<String>,
    /// Disabled DLCs; empty means every installed DLC is enabled.
    #[serde(default)]
    pub disabled_dlcs: Vec<String>,
}

/// Reads `dlc_load.json` from the Documents folder when present.
#[must_use]
pub fn read_dlc_load(documents_dir: Option<&Path>) -> DlcLoad {
    let Some(documents_dir) = documents_dir else {
        return DlcLoad::default();
    };
    std::fs::read_to_string(documents_dir.join("dlc_load.json"))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}
