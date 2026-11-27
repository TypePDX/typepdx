//! Variant-guard domination over synthetic projects.

use std::fs;
use std::path::Path;

use tpd_check::{CheckOptions, CheckReport, Code, check};
use tpd_config::{CwtDatabase, Provenance, Schema, generate};
use tpd_index::build as build_index;
use tpd_project::{MapEnvironment, Project, ProjectRequest, WorldSpace, load_project_with_env};
use tpd_resolve::ResolvedProject;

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

fn run(schema: &Schema, project: &Project) -> (CheckReport, ResolvedProject) {
    let world = WorldSpace::from_project(project, schema).expect("world space");
    let index = build_index(project, schema).expect("index");
    let resolved = tpd_resolve::resolve_project(project, schema, &index).expect("resolve");
    let report = check(
        project,
        schema,
        &index,
        &resolved,
        &CheckOptions::default(),
        Some(&world),
    );
    (report, resolved)
}

#[test]
fn reports_guard_domination() {
    let Some(schema) = schema() else {
        return;
    };
    let game = fake_game(&[
        (
            "common/game_rules/rules.txt",
            "TEST_focus_tree_selection = {\n name = \"TEST_FOCUS_TREE_SELECTION\"\n default = { name = A }\n option = { name = A }\n option = { name = B }\n}\n",
        ),
        (
            "common/national_focus/tree_a.txt",
            "focus_tree = {\n id = tree_a\n focus = {\n  id = FA\n  completion_reward = { add_political_power = 5 }\n }\n}\n",
        ),
        (
            "common/national_focus/tree_b.txt",
            "focus_tree = {\n id = tree_b\n focus = {\n  id = FB\n  available = { has_completed_focus = FA }\n }\n}\n",
        ),
        (
            "common/on_actions/00_test.txt",
            "on_actions = {\n on_startup = {\n  effect = {\n   if = {\n    limit = { has_game_rule = { rule = TEST_focus_tree_selection option = A } }\n    load_focus_tree = tree_a\n   }\n   if = {\n    limit = { has_game_rule = { rule = TEST_focus_tree_selection option = B } }\n    load_focus_tree = tree_b\n   }\n  }\n }\n}\n",
        ),
    ]);
    let (project, _documents) = load(game.path());
    let (report, _resolved) = run(&schema, &project);
    assert!(
        report.of_code(Code::GuardNotImplied).next().is_some(),
        "diagnostics: {:?}",
        report
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.message.as_str())
            .collect::<Vec<_>>()
    );
}

#[test]
fn guard_domination_uses_condition_and_definition_guards() {
    let Some(schema) = schema() else {
        return;
    };
    let game = fake_game(&[
        (
            "common/game_rules/rules.txt",
            "TEST_focus_tree_selection = {\n name = \"TEST_FOCUS_TREE_SELECTION\"\n default = { name = A }\n option = { name = A }\n option = { name = B }\n}\n",
        ),
        (
            "common/national_focus/tree_a.txt",
            "focus_tree = {\n id = tree_a\n focus = {\n  id = FA\n  completion_reward = { add_political_power = 5 }\n }\n}\n",
        ),
        (
            "common/national_focus/tree_b.txt",
            "focus_tree = {\n id = tree_b\n focus = {\n  id = FB\n  available = {\n   OR = {\n    NOT = { has_focus_tree = tree_a }\n    has_completed_focus = FA\n   }\n  }\n }\n focus = {\n  id = FC\n  completion_reward = { complete_national_focus = FA }\n }\n}\n",
        ),
        (
            "common/on_actions/00_test.txt",
            "on_actions = {\n on_startup = {\n  effect = {\n   if = {\n    limit = { has_game_rule = { rule = TEST_focus_tree_selection option = A } }\n    load_focus_tree = tree_a\n   }\n   if = {\n    limit = { has_game_rule = { rule = TEST_focus_tree_selection option = B } }\n    load_focus_tree = tree_b\n   }\n  }\n }\n}\n",
        ),
        (
            "events/guard.txt",
            "add_namespace = test\ncountry_event = {\n id = test.1\n trigger = { has_game_rule = { rule = TEST_focus_tree_selection option = A } }\n immediate = { complete_national_focus = FA }\n}\ncountry_event = {\n id = test.2\n immediate = { complete_national_focus = FA }\n}\n",
        ),
    ]);
    let (project, _documents) = load(game.path());
    let (report, _resolved) = run(&schema, &project);
    let messages: Vec<&str> = report
        .of_code(Code::GuardNotImplied)
        .map(|diagnostic| diagnostic.message.as_str())
        .collect();
    // The `OR` branch is only evaluated when `has_focus_tree = tree_a` is true, which implies
    // tree_a's selection guard, so its FA reference is guarded. The event `trigger` gates the
    // immediate effect, so that reference is guarded too. Only FC's unconditional reward and
    // test.2's unconditional immediate stay reported.
    assert_eq!(messages.len(), 2, "{messages:?}");
    assert!(messages.iter().all(|message| message.contains("`FA`")));
}
