//! Definition rule matching regressions: alternative block shapes, subtype fields and
//! wildcard keys must not be reported as unknown or missing.

use std::fs;
use std::path::Path;

use tpd_config::{CwtDatabase, Provenance, Schema, generate};
use tpd_index::build as build_index;
use tpd_project::{MapEnvironment, Project, ProjectRequest, load_project_with_env};
use tpd_resolve::{ResolvedProject, ValueIssueKind, resolve_project};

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

fn resolve(schema: &Schema, project: &Project) -> ResolvedProject {
    let index = build_index(project, schema).expect("index");
    resolve_project(project, schema, &index).expect("resolve")
}

fn unresolved_fields(resolved: &ResolvedProject) -> Vec<(String, String)> {
    resolved
        .value_issues
        .iter()
        .filter(|issue| issue.kind == ValueIssueKind::UnknownField)
        .map(|issue| (issue.name.to_string(), issue.field.to_string()))
        .collect()
}

fn value_issues_for(resolved: &ResolvedProject, field: &str) -> usize {
    resolved
        .value_issues
        .iter()
        .filter(|issue| issue.kind == ValueIssueKind::ValueType && issue.field.as_str() == field)
        .count()
}

fn cardinality_violations_for(resolved: &ResolvedProject, field: &str) -> usize {
    resolved
        .cardinality_violations
        .iter()
        .filter(|violation| violation.field.as_str() == field)
        .count()
}

#[test]
fn idea_body_fields_are_declared() {
    let Some(schema) = schema() else {
        return;
    };
    let (project, _game, _documents) = fake_project(&[(
        "common/ideas/test.txt",
        "ideas = {\n\
         \tcountry = {\n\
         \t\tIDEA_A = {\n\
         \t\t\tname = IDEA_A\n\
         \t\t\tpicture = GFX_idea_a\n\
         \t\t\tallowed = { original_tag = GER }\n\
         \t\t\tmodifier = { stability_factor = 0.1 }\n\
         \t\t\tremoval_cost = 10\n\
         \t\t\ttraits = { test_trait }\n\
         \t\t}\n\
         \t}\n\
         }\n",
    )]);
    let resolved = resolve(&schema, &project);
    assert!(
        unresolved_fields(&resolved).is_empty(),
        "unknown idea fields: {:?}",
        unresolved_fields(&resolved)
    );
}

#[test]
fn character_role_blocks_are_accepted() {
    let Some(schema) = schema() else {
        return;
    };
    let (project, _game, _documents) = fake_project(&[(
        "common/characters/test.txt",
        "characters = {\n\
         \tGER_test = {\n\
         \t\tname = GER_test\n\
         \t\tportraits = { army = { small = GFX_portrait_test } }\n\
         \t\tcountry_leader = { ideology = nazism expire = 1950.1.1 }\n\
         \t\tadvisor = { slot = political_advisor idea_token = GER_test_advisor }\n\
         \t}\n\
         }\n",
    )]);
    let resolved = resolve(&schema, &project);
    assert!(
        unresolved_fields(&resolved).is_empty(),
        "unknown character fields: {:?}",
        unresolved_fields(&resolved)
    );
}

#[test]
fn news_event_title_and_desc_are_accepted() {
    let Some(schema) = schema() else {
        return;
    };
    let (project, _game, _documents) = fake_project(&[(
        "events/test.txt",
        "news_event = {\n\
         \tid = news.1\n\
         \ttitle = news.1.t\n\
         \tdesc = news.1.d\n\
         \tpicture = GFX_news.test\n\
         }\n",
    )]);
    let resolved = resolve(&schema, &project);
    assert!(
        unresolved_fields(&resolved).is_empty(),
        "unknown event fields: {:?}",
        unresolved_fields(&resolved)
    );
}

#[test]
fn focus_without_text_is_not_missing_a_field() {
    let Some(schema) = schema() else {
        return;
    };
    let (project, _game, _documents) = fake_project(&[(
        "common/national_focus/test.txt",
        "focus_tree = {\n\
         \tid = tree\n\
         \tfocus = {\n\
         \t\tid = FOCUS_A\n\
         \t\ticon = GFX_focus_a\n\
         \t\tx = 1\n\
         \t\ty = 2\n\
         \t\tcompletion_reward = { add_political_power = 50 }\n\
         \t}\n\
         }\n",
    )]);
    let resolved = resolve(&schema, &project);
    assert_eq!(cardinality_violations_for(&resolved, "text"), 0);
    assert_eq!(cardinality_violations_for(&resolved, "icon"), 0);
}

#[test]
fn division_name_numeric_keys_are_wildcards() {
    let Some(schema) = schema() else {
        return;
    };
    let (project, _game, _documents) = fake_project(&[(
        "common/units/names_divisions/test.txt",
        "GER_names = {\n\
         \tfor_countries = { GER }\n\
         \tdivision_types = { infantry }\n\
         \tordered = {\n\
         \t\t1 = { \"1. Division\" }\n\
         \t\t2 = { \"2. Division\" }\n\
         \t}\n\
         }\n",
    )]);
    let resolved = resolve(&schema, &project);
    assert!(
        unresolved_fields(&resolved).is_empty(),
        "unknown division-name fields: {:?}",
        unresolved_fields(&resolved)
    );
}

#[test]
fn check_variable_accepts_variable_names() {
    let Some(schema) = schema() else {
        return;
    };
    let (project, _game, _documents) = fake_project(&[(
        "common/scripted_effects/test.txt",
        "my_effect = {\n\
         \tcheck_variable = { num_units_offensive_combats > 6 }\n\
         \tcheck_variable = { temp > 0.45 }\n\
         }\n",
    )]);
    let resolved = resolve(&schema, &project);
    assert_eq!(
        value_issues_for(&resolved, "num_units_offensive_combats"),
        0
    );
    assert_eq!(value_issues_for(&resolved, "temp"), 0);
    assert!(
        unresolved_fields(&resolved).is_empty(),
        "unknown check_variable fields: {:?}",
        unresolved_fields(&resolved)
    );
}

#[test]
fn duplicate_rule_keys_are_alternatives() {
    let Some(schema) = schema() else {
        return;
    };
    let (project, _game, _documents) = fake_project(&[(
        "common/scripted_effects/test.txt",
        "my_effect = {\n\
         \tswap_ideas = {\n\
         \t\tremove_idea = GER_old\n\
         \t\tadd_idea = GER_new\n\
         \t}\n\
         }\n",
    )]);
    let resolved = resolve(&schema, &project);
    assert_eq!(value_issues_for(&resolved, "add_idea"), 0);
    assert_eq!(value_issues_for(&resolved, "remove_idea"), 0);
}

#[test]
fn shared_focus_without_joint_trigger_is_not_missing_a_field() {
    let Some(schema) = schema() else {
        return;
    };
    let (project, _game, _documents) = fake_project(&[(
        "common/national_focus/shared.txt",
        "shared_focus = {\n\
         \tid = SHARED_A\n\
         \ticon = GFX_focus_a\n\
         \tcompletion_reward = { add_political_power = 50 }\n\
         }\n",
    )]);
    let resolved = resolve(&schema, &project);
    assert_eq!(cardinality_violations_for(&resolved, "joint_trigger"), 0);
}

#[test]
fn character_instance_advisor_placeholder_is_open() {
    let Some(schema) = schema() else {
        return;
    };
    // CWTools declares `instance = { advisor = { } }` as a placeholder and the advisor fields
    // in a sibling subtype. The merged view must accept the role body, not report its fields.
    let (project, _game, _documents) = fake_project(&[(
        "common/characters/test.txt",
        "characters = {\n\
         \tGER_test = {\n\
         \t\tname = GER_test\n\
         \t\tinstance = {\n\
         \t\t\tadvisor = { slot = political_advisor idea_token = GER_test_advisor }\n\
         \t\t}\n\
         \t}\n\
         }\n",
    )]);
    let resolved = resolve(&schema, &project);
    assert!(
        unresolved_fields(&resolved).is_empty(),
        "unknown instance fields: {:?}",
        unresolved_fields(&resolved)
    );
}

#[test]
fn runtime_values_are_not_type_checked() {
    let Some(schema) = schema() else {
        return;
    };
    let (project, _game, _documents) = fake_project(&[(
        "common/scripted_effects/test.txt",
        "my_effect = {\n\
         \tadd_timed_unit_leader_trait = { trait = test_trait days = @DAYS_DETERMINED }\n\
         \tclamp_temp_variable = { var = num_damaged min = 0 max = 10 }\n\
         \tset_variable = { var = score value = GER.ger_score }\n\
         }\n",
    )]);
    let resolved = resolve(&schema, &project);
    let dynamic: Vec<&str> = resolved
        .value_issues
        .iter()
        .filter(|issue| issue.kind == ValueIssueKind::ValueType)
        .map(|issue| issue.field.as_str())
        .collect();
    assert!(
        !dynamic.contains(&"days") && !dynamic.contains(&"var") && !dynamic.contains(&"value"),
        "runtime values must not be type-checked: {dynamic:?}"
    );
}
