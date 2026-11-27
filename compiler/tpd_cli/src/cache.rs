//! Layered, content-addressed caches.
//!
//! Cache entries live under `.typepdx/cache/` by default (override with
//! `TYPEPDX_CACHE_DIR`). Every entry is keyed by the inputs that determine its value:
//!
//! - schema generation: keyed by the CWTools config tree contents and the lock file;
//! - content index: keyed by the schema digest and the project fingerprint;
//! - `build` output: keyed per source by its contents plus the project fingerprint.
//!
//! A project fingerprint is the sorted `path/length/modification-time` of every effective
//! file. It is cheap to compute (no file contents are read) and answers the only question a
//! cache key needs: "is this the same project state?". The `check` report is deliberately not
//! cached: its input is the whole resolution, which the session already recomputes from at
//! most two parses per file, and replaying a stale report from a whole-project key would hide
//! that work.
//!
//! Cache I/O is best effort: unreadable or corrupt entries are ignored and rewritten.

use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::{Serialize, de::DeserializeOwned};
use tpd_config::Schema;
use tpd_project::Project;

/// Bump when the cache entry format changes or the cached values would be derived
/// differently from the same project inputs.
pub const CACHE_VERSION: &str = "12";

/// Environment variable that overrides the cache directory.
pub const CACHE_DIR_ENV: &str = "TYPEPDX_CACHE_DIR";

/// Cache handle.
#[derive(Debug, Clone)]
pub struct Cache {
    root: PathBuf,
    enabled: bool,
}

impl Cache {
    /// Opens a cache at an explicit directory (used by tests).
    #[must_use]
    pub fn at(root: impl Into<PathBuf>, enabled: bool) -> Self {
        Self {
            root: root.into(),
            enabled,
        }
    }

    /// Opens the default cache, honouring [`CACHE_DIR_ENV`].
    #[must_use]
    pub fn discover(no_cache: bool) -> Self {
        let root = std::env::var_os(CACHE_DIR_ENV)
            .map_or_else(|| PathBuf::from(".typepdx/cache"), PathBuf::from);
        Self::at(root, !no_cache)
    }

    /// True when reads and writes are enabled.
    #[must_use]
    pub const fn enabled(&self) -> bool {
        self.enabled
    }

    /// Loads one entry, returning `None` for misses, corrupt entries or disabled caches.
    #[must_use]
    pub fn load<T: DeserializeOwned>(&self, namespace: &str, key: &str) -> Option<T> {
        if !self.enabled {
            return None;
        }
        let path = self.path(namespace, key);
        let text = std::fs::read_to_string(path).ok()?;
        serde_json::from_str(&text).ok()
    }

    /// Stores one entry; cache write failures are ignored by design.
    pub fn store<T: Serialize>(&self, namespace: &str, key: &str, value: &T) {
        if !self.enabled {
            return;
        }
        let Ok(text) = serde_json::to_string(value) else {
            return;
        };
        let path = self.path(namespace, key);
        let Some(parent) = path.parent() else {
            return;
        };
        if std::fs::create_dir_all(parent).is_err() {
            return;
        }
        let temporary = path.with_extension("json.tmp");
        if std::fs::write(&temporary, text).is_err() {
            return;
        }
        let _ = std::fs::rename(&temporary, &path);
    }

    fn path(&self, namespace: &str, key: &str) -> PathBuf {
        self.root.join(format!("{namespace}-{key}.json"))
    }

    /// Cache directory.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Existing cache entries, sorted by file name.
    #[must_use]
    pub fn entries(&self) -> Vec<CacheEntry> {
        let Ok(entries) = std::fs::read_dir(&self.root) else {
            return Vec::new();
        };
        let mut cache_entries: Vec<CacheEntry> = entries
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let path = entry.path();
                if !path.is_file()
                    || path.extension().and_then(|extension| extension.to_str()) != Some("json")
                {
                    return None;
                }
                let name = path.file_name()?.to_string_lossy().into_owned();
                let namespace = name.split('-').next().unwrap_or("unknown").to_owned();
                let bytes = std::fs::metadata(&path).map(|meta| meta.len()).unwrap_or(0);
                Some(CacheEntry {
                    namespace,
                    path,
                    bytes,
                })
            })
            .collect();
        cache_entries.sort_by(|left, right| left.path.cmp(&right.path));
        cache_entries
    }

    /// Deletes every entry and returns the number of removed files.
    pub fn clean(&self) -> usize {
        let entries = self.entries();
        let mut removed = 0_usize;
        for entry in entries {
            if std::fs::remove_file(&entry.path).is_ok() {
                removed = removed.saturating_add(1);
            }
        }
        removed
    }
}

/// One cache entry on disk.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct CacheEntry {
    /// Entry namespace (the part before the first `-`).
    pub namespace: String,
    /// Absolute entry path.
    pub path: PathBuf,
    /// File length in bytes.
    pub bytes: u64,
}

/// Hashes arbitrary key parts into a hex digest.
#[must_use]
pub fn hash_key(parts: &[&str]) -> String {
    let mut hasher = blake3::Hasher::new();
    for part in parts {
        hasher.update(part.as_bytes());
        hasher.update(b"\0");
    }
    hasher.finalize().to_hex().to_string()
}

/// Fingerprint of one file from metadata only: relative path, length and modification time.
///
/// The project fingerprint must stay cheap enough to compute on every command; reading and
/// hashing every file made cache-key computation more expensive than the work it guarded.
fn metadata_fingerprint(relative: &str, path: &Path) -> String {
    let metadata = std::fs::metadata(path);
    let length = metadata.as_ref().map(std::fs::Metadata::len).unwrap_or(0);
    let modified = metadata
        .ok()
        .and_then(|metadata| metadata.modified().ok())
        .and_then(|modified| modified.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |duration| duration.as_nanos());
    format!("{relative}\t{length}\t{modified}")
}

/// Fingerprint of one file's contents (relative path, length and a BLAKE3 hash).
fn content_fingerprint(relative: &str, path: &Path) -> String {
    let bytes = std::fs::read(path).unwrap_or_default();
    let length = bytes.len();
    let hash = blake3::hash(&bytes).to_hex();
    format!("{relative}\t{length}\t{hash}")
}

/// Fingerprint of every effective project file, sorted by relative path.
#[must_use]
pub fn project_fingerprint(project: &Project) -> String {
    let mut rows: Vec<String> = project
        .files()
        .files()
        .iter()
        .map(|file| metadata_fingerprint(file.relative.as_str(), &file.path))
        .collect();
    rows.sort();
    hash_key(&rows.iter().map(String::as_str).collect::<Vec<_>>())
}

/// Fingerprint of a CWTools config tree, sorted by relative path.
#[must_use]
pub fn config_fingerprint(config: &Path) -> String {
    let mut rows = Vec::new();
    collect_config_files(config, config, &mut rows);
    rows.sort();
    hash_key(&rows.iter().map(String::as_str).collect::<Vec<_>>())
}

fn collect_config_files(root: &Path, directory: &Path, rows: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            collect_config_files(root, &path, rows);
        } else {
            let relative = path
                .strip_prefix(root)
                .map(|relative| relative.to_string_lossy().replace('\\', "/"))
                .unwrap_or_default();
            rows.push(content_fingerprint(&relative, &path));
        }
    }
}

/// Digest of the generated schema tables.
#[must_use]
pub fn schema_digest(schema: &Schema) -> String {
    schema
        .summary()
        .map(|summary| summary.digest)
        .unwrap_or_default()
}

/// Cache key for the content index of a project.
#[must_use]
pub fn index_key(schema: &Schema, project: &Project) -> String {
    hash_key(&[
        CACHE_VERSION,
        tool_version(),
        &schema_digest(schema),
        &project_fingerprint(project),
    ])
}

/// Cache key for a schema generated from a config tree and lock file.
#[must_use]
pub fn schema_key(config: &Path, lock: Option<&Path>) -> String {
    let lock_fingerprint = lock
        .map(|path| std::fs::read_to_string(path).unwrap_or_default())
        .unwrap_or_default();
    hash_key(&[
        CACHE_VERSION,
        tool_version(),
        &config_fingerprint(config),
        &lock_fingerprint,
    ])
}

/// Cache key for one compiled `.tpd` source.
#[must_use]
pub fn build_key(
    schema: &Schema,
    project: &Project,
    source: &str,
    worlds: &[(String, String)],
    dlcs: &[String],
) -> String {
    let mut worlds = worlds.to_vec();
    worlds.sort();
    let mut dlcs = dlcs.to_vec();
    dlcs.sort();
    let options = format!(
        "worlds={};dlcs={}",
        worlds
            .iter()
            .map(|(rule, option)| format!("{rule}={option}"))
            .collect::<Vec<_>>()
            .join(","),
        dlcs.join(",")
    );
    hash_key(&[
        CACHE_VERSION,
        tool_version(),
        &schema_digest(schema),
        &project_fingerprint(project),
        &options,
        source,
    ])
}

/// Tool version string participating in every cache key.
#[must_use]
pub fn tool_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
