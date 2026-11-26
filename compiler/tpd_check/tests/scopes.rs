//! Effect/trigger scope inference over synthetic projects.

use std::fs;
use std::path::Path;

use tpd_check::{CheckOptions, Code, check};
use tpd_config::{CwtDatabase, Provenance, Schema, generate};
use tpd_index::build as build_index;
use tpd_project::{MapEnvironment, Project, ProjectRequest, load_project_with_env};
use tpd_resolve::resolve_project;

fn schema() -> Option<Schema> {
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../third_party/cwtools-hoi4-config/Config");
    if !root.is_dir() {
        eprintln!("skipping: CWTools submodule not checked out");
        return None;
    }
    let database = CwtDatabase::load_dir(&root).expect("load CWTools config");
    Some(generate(
        &database,
        Provenance {
            repo: String::new(),
            commit: String::new(),
            pinned_at: String::new(),
        },
    ))
}

fn write(path: &Path, contents: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create dirs");
    }
    fs::write(path, contents).expect("write");
}

fn fake_game(files: &[(&str, &str)]) -> tempfile::TempDir {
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
    game
}

fn load(game: &Path) -> (Project, tempfile::TempDir) {
    let documents = tempfile::tempdir().expect("documents");
    let request = ProjectRequest {
        game_dir: Some(game.to_path_buf()),
        mod_paths: Vec::new(),
        load_enabled_mods: false,
        documents_dir: Some(documents.path().to_path_buf()),
    };
    let project = load_project_with_env(&request, &MapEnvironment::new()).expect("project");
    (project, documents)
}

fn scope_mismatches(schema: &Schema, project: &Project) -> Vec<String> {
    let index = build_index(project, schema).expect("index");
    let resolved = resolve_project(project, schema, &index).expect("resolve");
    let report = check(
        project,
        schema,
        &index,
        &resolved,
        &CheckOptions::default(),
        None,
    );
    report
        .of_code(Code::ScopeMismatch)
        .map(|diagnostic| diagnostic.message.clone())
        .collect()
}

/// `any_owned_state` declares `## push_scope = state` in CWTools, so its block runs in state
/// scope: `is_core_of` is valid there. The same trigger directly in country scope stays a
/// genuine violation, which proves the check still fires.
#[test]
fn trigger_iterators_lower_their_block_in_the_pushed_scope() {
    let Some(schema) = schema() else {
        return;
    };
    let game = fake_game(&[(
        "common/ai_strategy/FIN.txt",
        "FIN_nested = {\n enable = {\n  tag = FIN\n  SOV = { any_owned_state = { is_core_of = FIN } }\n }\n}\nFIN_country_scope = {\n enable = {\n  SOV = { is_core_of = FIN }\n }\n}\n",
    )]);
    let (project, _documents) = load(game.path());
    let mismatches = scope_mismatches(&schema, &project);
    let core_mismatches: Vec<&String> = mismatches
        .iter()
        .filter(|message| message.contains("is_core_of"))
        .collect();
    assert_eq!(
        core_mismatches.len(),
        1,
        "only the country-scope use is a violation: {mismatches:?}"
    );
    assert!(
        core_mismatches[0].contains("scope `country`"),
        "{mismatches:?}"
    );
}
