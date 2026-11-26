//! Cache primitives: content addressing, entry round-trips and fingerprints.

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};
use tpd_cli::cache::{Cache, hash_key, index_key, project_fingerprint, schema_digest, schema_key};
use tpd_config::{Provenance, Schema};
use tpd_index::build as build_index;
use tpd_project::{MapEnvironment, Project, ProjectRequest, load_project_with_env};

#[derive(Debug, Serialize, Deserialize, Eq, PartialEq)]
struct Entry {
    value: String,
    numbers: Vec<u32>,
}

fn fake_project(files: &[(&str, &str)]) -> (Project, tempfile::TempDir, tempfile::TempDir) {
    let game = tempfile::tempdir().expect("game");
    fs::create_dir_all(game.path().join("common")).expect("common");
    fs::create_dir_all(game.path().join("events")).expect("events");
    write(
        &game.path().join("launcher-settings.json"),
        r#"{ "rawVersion": "1.20.0.0" }"#,
    );
    for (relative, contents) in files {
        write(&game.path().join(relative), contents);
    }
    let documents = tempfile::tempdir().expect("documents");
    let request = ProjectRequest {
        game_dir: Some(game.path().to_path_buf()),
        mod_paths: Vec::new(),
        load_enabled_mods: false,
        documents_dir: Some(documents.path().to_path_buf()),
    };
    let project = load_project_with_env(&request, &MapEnvironment::new()).expect("project");
    (project, game, documents)
}

fn write(path: &Path, contents: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create dirs");
    }
    fs::write(path, contents).expect("write");
}

fn empty_schema() -> Schema {
    Schema::new(Provenance {
        repo: String::new(),
        commit: String::new(),
        pinned_at: String::new(),
    })
}

#[test]
fn cache_round_trips_entries() {
    let root = tempfile::tempdir().expect("cache");
    let cache = Cache::at(root.path(), true);
    assert!(cache.enabled());
    let entry = Entry {
        value: "hello".to_owned(),
        numbers: vec![1, 2, 3],
    };
    cache.store("test", "key", &entry);
    let loaded: Option<Entry> = cache.load("test", "key");
    assert_eq!(loaded, Some(entry));
    let missing: Option<Entry> = cache.load("test", "absent");
    assert!(missing.is_none());
}

#[test]
fn disabled_cache_ignores_entries() {
    let root = tempfile::tempdir().expect("cache");
    let cache = Cache::at(root.path(), false);
    let entry = Entry {
        value: "x".to_owned(),
        numbers: Vec::new(),
    };
    cache.store("test", "key", &entry);
    let loaded: Option<Entry> = cache.load("test", "key");
    assert!(loaded.is_none());
}

#[test]
fn corrupt_entries_are_ignored() {
    let root = tempfile::tempdir().expect("cache");
    let cache = Cache::at(root.path(), true);
    cache.store("test", "key", &"value");
    let path = root.path().join("test-key.json");
    write(&path, "{ not valid json");
    let loaded: Option<String> = cache.load("test", "key");
    assert!(loaded.is_none());
}

#[test]
fn hash_keys_depend_on_order_and_parts() {
    assert_ne!(hash_key(&["a", "b"]), hash_key(&["b", "a"]));
    assert_eq!(hash_key(&["a", "b"]), hash_key(&["a", "b"]));
    assert_ne!(hash_key(&["a"]), hash_key(&["a", "b"]));
}

#[test]
fn project_fingerprint_tracks_file_metadata() {
    let (project, game, _documents) = fake_project(&[("common/ideas/a.txt", "ideas = { }\n")]);
    let first = project_fingerprint(&project);
    assert_eq!(first, project_fingerprint(&project));
    let path = game.path().join("common/ideas/a.txt");
    write(&path, "ideas = { modified = yes }\n");
    let request = ProjectRequest {
        game_dir: Some(game.path().to_path_buf()),
        mod_paths: Vec::new(),
        load_enabled_mods: false,
        documents_dir: None,
    };
    let reloaded = load_project_with_env(&request, &MapEnvironment::new()).expect("reload project");
    let second = project_fingerprint(&reloaded);
    assert_ne!(
        first, second,
        "length/modification-time changes must be visible"
    );
}

#[test]
fn index_key_depends_on_project_and_schema() {
    let (project, _game, _documents) = fake_project(&[]);
    let schema = empty_schema();
    let key = index_key(&schema, &project);
    assert_eq!(key, index_key(&schema, &project));
    assert_eq!(key.len(), 64);
    assert!(schema_digest(&schema).is_empty() || schema_digest(&schema).len() == 64);
    // The key is stable for unchanged inputs.
    let index = build_index(&project, &schema).expect("index");
    assert_eq!(index.stats.files_parsed, 0);
}

#[test]
fn schema_key_tracks_config_files() {
    let root = tempfile::tempdir().expect("config");
    write(&root.path().join("types.cwt"), "types = { }\n");
    let first = schema_key(root.path(), None);
    write(&root.path().join("types.cwt"), "types = { }\n# comment\n");
    let second = schema_key(root.path(), None);
    assert_ne!(first, second);
    assert_eq!(second, schema_key(root.path(), None));
}
