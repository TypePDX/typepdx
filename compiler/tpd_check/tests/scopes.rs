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

/// `PREV` inside an iterator block is the scope the pushed scope came from: the R56 pattern
/// `random_owned_state = { limit = { PREV = { has_full_control_of_state = PREV } } }` runs in
/// state scope but `PREV` is the enclosing country, so it is not a scope violation. The
/// same country trigger directly in the state iterator is still reported, which proves the
/// check keeps firing.
#[test]
fn predecessor_inside_iterators_resolves_to_the_enclosing_scope() {
    let Some(schema) = schema() else {
        return;
    };
    let game = fake_game(&[(
        "common/ai_strategy/FIN.txt",
        "FIN_prev = {\n enable = {\n  tag = FIN\n  SOV = {\n   any_owned_state = { has_full_control_of_state = FIN }\n   random_owned_state = { limit = { PREV = { has_full_control_of_state = PREV } } }\n  }\n }\n}\n",
    )]);
    let (project, _documents) = load(game.path());
    let mismatches = scope_mismatches(&schema, &project);
    let control: Vec<&String> = mismatches
        .iter()
        .filter(|message| message.contains("has_full_control_of_state"))
        .collect();
    assert_eq!(
        control.len(),
        1,
        "only the state-scope use is a violation: {mismatches:?}"
    );
    assert!(control[0].contains("scope `state`"), "{mismatches:?}");
}

/// `is_subscope_of` makes a sub-scope satisfy parent-scope calls: the CWTools config marks
/// `character` as a sub-scope of `country`, so country triggers are valid in a character
/// block, while a state block still reports them.
#[test]
fn character_scope_accepts_country_triggers_through_the_scope_hierarchy() {
    let Some(schema) = schema() else {
        return;
    };
    let game = fake_game(&[(
        "common/ai_strategy/FIN.txt",
        "FIN_nested = {\n enable = {\n  SOV = {\n   character = { has_government = neutrality }\n   state = { has_government = neutrality }\n  }\n }\n}\n",
    )]);
    let (project, _documents) = load(game.path());
    let mismatches = scope_mismatches(&schema, &project);
    let government: Vec<&String> = mismatches
        .iter()
        .filter(|message| message.contains("has_government"))
        .collect();
    assert_eq!(government.len(), 1, "{mismatches:?}");
    assert!(government[0].contains("scope `state`"), "{mismatches:?}");
}

/// Definition trigger fields use their subtype-selected annotation: a state-targeted decision
/// runs `target_trigger` in state scope, a country-targeted one in country scope.
#[test]
fn definition_trigger_fields_use_subtype_selected_scopes() {
    let Some(schema) = schema() else {
        return;
    };
    let game = fake_game(&[(
        "common/decisions/test.txt",
        "test_category = {\n TEST_state_decision = {\n  icon = GFX_decision_test\n  state_target = yes\n  target_trigger = { FROM = { is_owned_by = ROOT } }\\n  available = { tag = ROOT }\n  complete_effect = { add_political_power = 1 }\n }\n TEST_country_decision = {\n  icon = GFX_decision_test\n  target_trigger = { tag = ROOT }\n  available = { tag = ROOT }\n  complete_effect = { add_political_power = 1 }\n }\n}\n",
    )]);
    let (project, _documents) = load(game.path());
    let mismatches = scope_mismatches(&schema, &project);
    let relevant: Vec<&String> = mismatches
        .iter()
        .filter(|message| message.contains("is_owned_by") || message.contains("`tag`"))
        .collect();
    assert!(relevant.is_empty(), "{mismatches:?}");
}

/// Localisation-command payloads are data: placeholders such as `STATE = [447.GetName]` are
/// not script calls checked against the enclosing scope.
#[test]
fn localisation_command_payloads_are_not_scope_checked() {
    let Some(schema) = schema() else {
        return;
    };
    let game = fake_game(&[(
        "common/national_focus/test.txt",
        "focus_tree = {\n id = tree\n focus = {\n  id = TEST_focus\n  x = 0\n  y = 0\n  cost = 10\n  trigger = {\n   custom_override_tooltip = {\n    tooltip = {\n     localization_key = TEST_KEY\n     NUM_DIVISIONS = 0\n     STATE = [447.GetName]\n    }\n   }\n  }\n  completion_reward = { add_political_power = 1 }\n }\n}\n",
    )]);
    let (project, _documents) = load(game.path());
    let mismatches = scope_mismatches(&schema, &project);
    assert!(
        !mismatches.iter().any(|message| message.contains("STATE")),
        "{mismatches:?}"
    );
}

/// A `var:` scope expression resolves at run time, so its block runs in an unknown scope and
/// its contents are not checked against the statically enclosing scope.
#[test]
fn dynamic_variable_scopes_do_not_inherit_the_enclosing_scope() {
    let Some(schema) = schema() else {
        return;
    };
    let game = fake_game(&[(
        "common/ai_strategy/FIN.txt",
        "FIN_nested = {\n enable = {\n  SOV = {\n   var:target_state = { controller = { tag = ROOT } }\n  }\n }\n}\n",
    )]);
    let (project, _documents) = load(game.path());
    let mismatches = scope_mismatches(&schema, &project);
    assert!(
        !mismatches
            .iter()
            .any(|message| message.contains("controller")),
        "{mismatches:?}"
    );
}

/// A definition field's block context comes from the type rule: joint focus rewards are
/// effect blocks, so their iterators push scopes like any other effect block.
#[test]
fn definition_effect_fields_use_the_type_rule_context() {
    let Some(schema) = schema() else {
        return;
    };
    let game = fake_game(&[(
        "common/national_focus/test.txt",
        "focus_tree = {\n id = tree\n focus = {\n  id = TEST_focus\n  x = 0\n  y = 0\n  cost = 10\n  completion_reward_joint_originator = {\n   every_state = {\n    limit = { is_owned_by = ROOT }\n   }\n  }\n }\n}\n",
    )]);
    let (project, _documents) = load(game.path());
    let mismatches = scope_mismatches(&schema, &project);
    assert!(
        !mismatches
            .iter()
            .any(|message| message.contains("is_owned_by")),
        "{mismatches:?}"
    );
}
