//! End-to-end checker behaviour over synthetic projects.

use std::collections::HashSet;
use std::fs;
use std::path::Path;

use tpd_check::{CheckOptions, CheckReport, Code, DIAGNOSTIC_GROUPS, check, expand_deny_codes};
use tpd_config::{CwtDatabase, Provenance, Schema, generate};
use tpd_index::build as build_index;
use tpd_project::Clause;
use tpd_project::{MapEnvironment, Project, ProjectRequest, WorldSpace, load_project_with_env};
use tpd_resolve::{RefKind, Reference, ResolvedProject, resolve_project};
use tpd_span::{FileSpan, Name, Span};

/// Diagnostic site for a project-relative file.
fn site(project: &Project, relative: &str) -> FileSpan {
    let id = project
        .files()
        .id(relative)
        .unwrap_or_else(|| panic!("missing file `{relative}`"));
    FileSpan::new(id, Span::new(0, 1))
}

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

fn load(game: &Path, mods: Vec<std::path::PathBuf>) -> (Project, tempfile::TempDir) {
    let documents = tempfile::tempdir().expect("documents");
    let request = ProjectRequest {
        game_dir: Some(game.to_path_buf()),
        mod_paths: mods,
        load_enabled_mods: false,
        documents_dir: Some(documents.path().to_path_buf()),
    };
    let project = load_project_with_env(&request, &MapEnvironment::new()).expect("project");
    (project, documents)
}

fn run(
    schema: &Schema,
    project: &Project,
    options: &CheckOptions,
    world: Option<&WorldSpace>,
) -> (CheckReport, ResolvedProject) {
    let index = build_index(project, schema).expect("index");
    let resolved = resolve_project(project, schema, &index).expect("resolve");
    let report = check(project, schema, &index, &resolved, options, world);
    (report, resolved)
}

fn codes(report: &CheckReport) -> HashSet<Code> {
    report
        .diagnostics
        .iter()
        .filter_map(|diagnostic| diagnostic.code)
        .collect()
}

#[test]
fn reports_missing_english_and_translation_coverage() {
    let Some(schema) = schema() else {
        return;
    };
    let game = fake_game(&[
        (
            "localisation/english/a_l_english.yml",
            "l_english:\n A_KEY:0 \"A\"\n C_KEY:0 \"C\"\n",
        ),
        (
            "localisation/german/a_l_german.yml",
            "l_german:\n A_KEY:0 \"A\"\n B_KEY:0 \"B\"\n",
        ),
        (
            "events/a.txt",
            "add_namespace = test\ncountry_event = { id = test.1 title = B_KEY }\n",
        ),
    ]);
    let (project, _documents) = load(game.path(), Vec::new());
    let (report, _resolved) = run(&schema, &project, &CheckOptions::default(), None);
    assert!(
        report
            .of_code(Code::MissingEnglishLocalisation)
            .next()
            .is_some(),
        "{:?}",
        report.diagnostics
    );
    assert!(
        report.of_code(Code::LocalisationCoverage).next().is_some(),
        "{:?}",
        report.diagnostics
    );
}

#[test]
fn reported_fixture_issues() {
    let Some(schema) = schema() else {
        return;
    };
    let game = fake_game(&[
        (
            "common/national_focus/a.txt",
            "focus_tree = {\n id = tree\n focus = {\n  id = FOCUS_A\n  available = { has_completed_focus = MISSING_FOCUS }\n  completion_reward = {\n   add_political_power = 50\n   add_ideas = MISSING_IDEA\n  }\n }\n focus = { id = DUP }\n}\n",
        ),
        (
            "common/national_focus/b.txt",
            "focus_tree = {\n id = tree_b\n focus = { id = DUP }\n}\n",
        ),
        (
            "common/scripted_effects/e.txt",
            "my_effect = { definitely_not_an_effect = yes }\n",
        ),
    ]);
    let (project, _documents) = load(game.path(), Vec::new());
    let options = CheckOptions {
        strict: true,
        ..CheckOptions::default()
    };
    let (report, _resolved) = run(&schema, &project, &options, None);
    let found = codes(&report);
    assert!(found.contains(&Code::UnknownEffect), "{found:?}");
    assert!(found.contains(&Code::UndefinedReference), "{found:?}");
    assert!(found.contains(&Code::DuplicateDefinition), "{found:?}");
    assert!(report.diagnostics.iter().any(|diagnostic| diagnostic.code
        == Some(Code::UndefinedReference)
        && diagnostic.message.contains("MISSING_FOCUS")));
    assert!(report.has_errors());
}

#[test]
fn reports_missing_localisation_and_gfx() {
    let Some(schema) = schema() else {
        return;
    };
    let game = fake_game(&[
        (
            "events/a.txt",
            "add_namespace = test\ncountry_event = {\n id = test.1\n title = MISSING_LOC\n desc = MISSING_DESC\n immediate = { add_political_power = 5 }\n}\n",
        ),
        (
            "common/ideas/a.txt",
            "ideas = {\n country = {\n  TEST_IDEA = { picture = GFX_missing_icon }\n }\n}\n",
        ),
        (
            "localisation/english/existing_l_english.yml",
            "l_english:\n EXISTING_KEY:0 \"text\"\n",
        ),
        (
            "interface/existing.gfx",
            "spriteTypes = {\n spriteType = {\n  name = GFX_existing\n  texturefile = \"gfx/existing.dds\"\n }\n}\n",
        ),
    ]);
    let (project, _documents) = load(game.path(), Vec::new());
    let (report, _resolved) = run(&schema, &project, &CheckOptions::default(), None);
    let found = codes(&report);
    assert!(found.contains(&Code::UndefinedLocalisation), "{found:?}");
    assert!(found.contains(&Code::UndefinedSprite), "{found:?}");
}

#[test]
fn reports_focus_cycles_and_cross_tree_prerequisites() {
    let Some(schema) = schema() else {
        return;
    };
    let game = fake_game(&[
        (
            "common/national_focus/a.txt",
            "focus_tree = {\n id = tree_a\n focus = {\n  id = A1\n  prerequisite = { focus = A2 }\n }\n focus = {\n  id = A2\n  prerequisite = { focus = A1 }\n }\n focus = {\n  id = A3\n  prerequisite = { focus = B1 }\n }\n}\n",
        ),
        (
            "common/national_focus/b.txt",
            "focus_tree = {\n id = tree_b\n focus = { id = B1 }\n}\n",
        ),
    ]);
    let (project, _documents) = load(game.path(), Vec::new());
    let (report, _resolved) = run(&schema, &project, &CheckOptions::default(), None);
    let found = codes(&report);
    assert!(found.contains(&Code::PrerequisiteCycle), "{found:?}");
    assert!(found.contains(&Code::CrossTreePrerequisite), "{found:?}");
}

#[test]
fn mod_layer_flags_and_scripted_definitions() {
    let Some(schema) = schema() else {
        return;
    };
    let game = fake_game(&[("events/game.txt", "add_namespace = game\n")]);
    let module = tempfile::tempdir().expect("mod");
    write(&module.path().join("descriptor.mod"), "name=\"Test Mod\"\n");
    write(
        &module.path().join("common/scripted_effects/a.txt"),
        "USED_EFFECT = { add_political_power = 1 }\nUNUSED_EFFECT = { add_political_power = 2 }\nFLAG_EFFECT = { set_country_flag = UNUSED_FLAG }\n",
    );
    write(
        &module.path().join("events/a.txt"),
        "add_namespace = test\ncountry_event = {\n id = test.1\n immediate = { USED_EFFECT = yes FLAG_EFFECT = yes }\n trigger = { has_country_flag = MISSING_FLAG }\n}\n",
    );
    let (project, _documents) = load(game.path(), vec![module.path().to_path_buf()]);
    let (report, _resolved) = run(&schema, &project, &CheckOptions::default(), None);
    let found = codes(&report);
    assert!(found.contains(&Code::UnusedScripted), "{found:?}");
    assert!(found.contains(&Code::FlagSetNeverChecked), "{found:?}");
    assert!(found.contains(&Code::FlagCheckedNeverSet), "{found:?}");
    assert!(
        report
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == Some(Code::UnusedScripted)
                && diagnostic.message.contains("UNUSED_EFFECT"))
    );
}

#[test]
fn suppressions_and_deny_promotion() {
    let Some(schema) = schema() else {
        return;
    };
    let game = fake_game(&[(
        "events/a.txt",
        "add_namespace = test\ncountry_event = {\n id = test.1\n immediate = {\n  # typepdx: allow-next(TPD1001)\n  definitely_not_an_effect = yes\n  another_unknown_effect = yes\n }\n}\n",
    )]);
    let (project, _documents) = load(game.path(), Vec::new());
    let (report, _resolved) = run(&schema, &project, &CheckOptions::default(), None);
    let messages: Vec<&str> = report
        .of_code(Code::UnknownEffect)
        .map(|diagnostic| diagnostic.message.as_str())
        .collect();
    assert!(
        messages
            .iter()
            .any(|message| message.contains("another_unknown_effect")),
        "{messages:?}"
    );
    assert!(
        !messages
            .iter()
            .any(|message| message.contains("definitely_not_an_effect")),
        "{messages:?}"
    );

    let denied = CheckOptions {
        deny_codes: expand_deny_codes(["TPD1001"]).expect("valid code"),
        ..CheckOptions::default()
    };
    let (report, _resolved) = run(&schema, &project, &denied, None);
    assert!(report.has_errors());
}

#[test]
fn default_severity_is_warning_and_strict_promotes() {
    let Some(schema) = schema() else {
        return;
    };
    let game = fake_game(&[(
        "events/a.txt",
        "add_namespace = test\ncountry_event = { id = test.1 immediate = { definitely_not_an_effect = yes } }\n",
    )]);
    let (project, _documents) = load(game.path(), Vec::new());
    let (report, _resolved) = run(&schema, &project, &CheckOptions::default(), None);
    assert_eq!(report.stats.errors, 0);
    assert!(report.stats.warnings > 0);
    assert!(report.of_code(Code::UnknownEffect).next().is_some());

    let strict = CheckOptions {
        strict: true,
        ..CheckOptions::default()
    };
    let (report, _resolved) = run(&schema, &project, &strict, None);
    assert!(report.has_errors());
}

#[test]
fn allow_unknown_suppresses_names() {
    let Some(schema) = schema() else {
        return;
    };
    let game = fake_game(&[(
        "events/a.txt",
        "add_namespace = test\ncountry_event = { id = test.1 immediate = { definitely_not_an_effect = yes } }\n",
    )]);
    let (project, _documents) = load(game.path(), Vec::new());
    let options = CheckOptions {
        allow_unknown: HashSet::from([Name::new("definitely_not_an_effect")]),
        ..CheckOptions::default()
    };
    let (report, _resolved) = run(&schema, &project, &options, None);
    assert!(report.of_code(Code::UnknownEffect).next().is_none());
}

#[test]
fn reports_undeclared_event_namespace() {
    let Some(schema) = schema() else {
        return;
    };
    let game = fake_game(&[("events/a.txt", "country_event = { id = missing.1 }\n")]);
    let (project, _documents) = load(game.path(), Vec::new());
    let (report, _resolved) = run(&schema, &project, &CheckOptions::default(), None);
    assert!(
        report
            .of_code(Code::UndeclaredEventNamespace)
            .any(|diagnostic| diagnostic.message.contains("missing"))
    );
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
    let (project, _documents) = load(game.path(), Vec::new());
    let world = WorldSpace::from_project(&project, &schema).expect("world space");
    let (report, _resolved) = run(&schema, &project, &CheckOptions::default(), Some(&world));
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
fn deny_groups_expand() {
    let codes = expand_deny_codes(["refs"]).expect("group");
    assert!(codes.contains(&Code::UndefinedReference));
    assert!(codes.contains(&Code::UndefinedSprite));
    let dataflow = expand_deny_codes(["dataflow"]).expect("dataflow group");
    assert!(dataflow.contains(&Code::TempVariableRead));
    assert!(dataflow.contains(&Code::EventTargetRead));

    let all = expand_deny_codes(["all"]).expect("all");
    assert!(all.contains(&Code::UnknownEffect));
    assert!(all.contains(&Code::FlagCheckedNeverSet));
    assert!(all.contains(&Code::TempVariableRead));

    for (_, group) in DIAGNOSTIC_GROUPS {
        assert!(!group.is_empty());
    }

    assert!(expand_deny_codes(["TPD9999"]).is_err());
}

#[test]
fn reports_unknown_fields_value_types_weights_and_nested_cardinality() {
    let config = "\
types = {
 type[test_thing] = {
  path = \"game/common/test_things\"
  name_field = \"id\"
  ## cardinality = 0..1
  field = int
  ## cardinality = 0..1
  nested = {
   ## cardinality = 0..1
   x = int
  }
 }
}
alias[effect:test_effect] = {
 ## cardinality = 0..1
 field = int
}
";
    let database =
        CwtDatabase::from_sources(&[(Name::new("test.cwt"), config.as_bytes())]).expect("database");
    let schema = generate(
        &database,
        Provenance {
            repo: String::new(),
            commit: String::new(),
            pinned_at: String::new(),
        },
    );
    let game = fake_game(&[
        (
            "events/a.txt",
            "add_namespace = test\ncountry_event = { id = test.1 immediate = { test_effect = { field = not_a_number bogus = yes } } }\n",
        ),
        (
            "common/test_things/a.txt",
            "test_thing = { id = ONE field = 1 nested = { x = 1 x = 2 } unknown_thing = yes }\n",
        ),
    ]);
    let (project, _documents) = load(game.path(), Vec::new());
    let (report, _resolved) = run(&schema, &project, &CheckOptions::default(), None);
    let found = codes(&report);
    assert!(found.contains(&Code::UnknownField), "{found:?}");
    assert!(found.contains(&Code::ValueType), "{found:?}");
    assert!(
        report
            .of_code(Code::UnknownField)
            .any(|diagnostic| diagnostic.message.contains("bogus")),
        "{found:?}"
    );
    assert!(
        report
            .of_code(Code::ValueType)
            .any(|diagnostic| diagnostic.message.contains("not_a_number")),
        "{found:?}"
    );
    assert!(
        report
            .of_code(Code::CardinalityViolation)
            .any(|diagnostic| diagnostic.message.contains("field `x`")),
        "{found:?}"
    );

    let weights = fake_game(&[(
        "common/scripted_effects/a.txt",
        "test_effect = {\n random_list = { bogus_weight = { add_political_power = 1 } 50 = { add_political_power = 2 } }\n ai_will_do = { factor = not_a_number }\n}\n",
    )]);
    let (project, _documents) = load(weights.path(), Vec::new());
    let empty = generate(
        &CwtDatabase::from_sources(&[(Name::new("empty.cwt"), b"types = { }".as_slice())])
            .expect("database"),
        Provenance {
            repo: String::new(),
            commit: String::new(),
            pinned_at: String::new(),
        },
    );
    let (report, _resolved) = run(&empty, &project, &CheckOptions::default(), None);
    // `bogus_weight` is a bare identifier: the engine treats it as a run-time variable, so it
    // is a valid weight even though it is not a numeric literal.
    assert!(
        report.of_code(Code::Weight).next().is_none(),
        "{:?}",
        report
            .of_code(Code::Weight)
            .map(|diagnostic| diagnostic.message.as_str())
            .collect::<Vec<_>>()
    );
}

#[test]
fn reports_transitively_dead_scripted_definitions() {
    let Some(schema) = schema() else {
        return;
    };
    let game = fake_game(&[]);
    let module = tempfile::tempdir().expect("mod");
    write(&module.path().join("descriptor.mod"), "name=\"Test Mod\"\n");
    write(
        &module.path().join("common/scripted_effects/a.txt"),
        "dead_root = { child_effect = { } }\nchild_effect = { add_political_power = 1 }\n",
    );
    let (project, _documents) = load(game.path(), vec![module.path().to_path_buf()]);
    let (report, _resolved) = run(&schema, &project, &CheckOptions::default(), None);
    let messages: Vec<&str> = report
        .of_code(Code::UnusedScripted)
        .map(|diagnostic| diagnostic.message.as_str())
        .collect();
    assert!(
        messages.iter().any(|message| message.contains("dead_root")),
        "{messages:?}"
    );
    assert!(
        messages
            .iter()
            .any(|message| message.contains("child_effect")),
        "{messages:?}"
    );
}

#[test]
fn reports_dlc_gating_only_when_enabled() {
    let Some(schema) = schema() else {
        return;
    };
    let game = fake_game(&[("events/a.txt", "add_namespace = game\n")]);
    let (project, _documents) = load(game.path(), Vec::new());
    let index = build_index(&project, &schema).expect("index");
    let mut resolved = ResolvedProject::default();
    resolved.dlc_uses.push(tpd_resolve::DlcUse {
        name: Name::new("some_dlc_effect"),
        dlc: Name::new("Test DLC"),
        site: site(&project, "events/a.txt"),
    });
    let report = check(
        &project,
        &schema,
        &index,
        &resolved,
        &CheckOptions::default(),
        None,
    );
    assert!(report.of_code(Code::DlcWithoutGuard).next().is_none());
    let enabled = CheckOptions {
        analysis_dlc_gate: true,
        ..CheckOptions::default()
    };
    let report = check(&project, &schema, &index, &resolved, &enabled, None);
    assert!(
        report
            .of_code(Code::DlcWithoutGuard)
            .any(|diagnostic| diagnostic.message.contains("Test DLC")),
        "{:?}",
        report.diagnostics
    );
}

#[test]
fn dataflow_analysis_is_opt_in() {
    let Some(schema) = schema() else {
        return;
    };
    let game = fake_game(&[(
        "common/scripted_effects/a.txt",
        "test_effect = {\n check_variable = { var = temp_missing value = 1 }\n}\n",
    )]);
    let (project, _documents) = load(game.path(), Vec::new());
    let (report, _resolved) = run(&schema, &project, &CheckOptions::default(), None);
    assert!(
        report.of_code(Code::TempVariableRead).next().is_none(),
        "dataflow must be opt-in"
    );
    let options = CheckOptions {
        analysis_dataflow: true,
        ..CheckOptions::default()
    };
    let (report, _resolved) = run(&schema, &project, &options, None);
    assert!(
        report
            .of_code(Code::TempVariableRead)
            .any(|diagnostic| diagnostic.message.contains("temp_missing")),
        "{:?}",
        report.diagnostics
    );
}

#[test]
fn small_gfx_variants_resolve_to_base_sprite() {
    let Some(schema) = schema() else {
        return;
    };
    let game = fake_game(&[
        (
            "interface/icons.gfx",
            "spriteTypes = {\n spriteType = {\n  name = GFX_test_icon\n  texturefile = \"gfx/test.dds\"\n }\n}\n",
        ),
        (
            "common/ideas/a.txt",
            "ideas = {\n country = {\n  TEST_IDEA = { picture = GFX_test_icon_small }\n }\n}\n",
        ),
        (
            "localisation/english/existing_l_english.yml",
            "l_english:\n EXISTING_KEY:0 \"text\"\n",
        ),
    ]);
    let (project, _documents) = load(game.path(), Vec::new());
    let (report, _resolved) = run(&schema, &project, &CheckOptions::default(), None);
    assert!(
        report.of_code(Code::UndefinedSprite).next().is_none(),
        "{:?}",
        report
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.code == Some(Code::UndefinedSprite))
            .map(|diagnostic| diagnostic.message.as_str())
            .collect::<Vec<_>>()
    );
}

#[test]
fn quoted_character_names_are_not_localisation_keys() {
    let Some(schema) = schema() else {
        return;
    };
    let game = fake_game(&[
        (
            "common/characters/a.txt",
            "characters = {\n TEST_char = { name = \"Display Name\" }\n}\n",
        ),
        (
            "localisation/english/existing_l_english.yml",
            "l_english:\n EXISTING_KEY:0 \"text\"\n",
        ),
    ]);
    let (project, _documents) = load(game.path(), Vec::new());
    let (report, _resolved) = run(&schema, &project, &CheckOptions::default(), None);
    assert!(
        report
            .of_code(Code::UndefinedLocalisation)
            .all(|diagnostic| !diagnostic.message.contains("Display Name"))
    );
}

#[test]
fn reports_field_cardinality_violations() {
    let config = "\
types = {
 type[test_thing] = {
  path = \"game/common/test_things\"
  name_field = \"id\"
  ## cardinality = 0..1
  field = int
 }
}
alias[effect:test_effect] = {
 ## cardinality = 0..1
 field = int
}
";
    let database =
        CwtDatabase::from_sources(&[(Name::new("test.cwt"), config.as_bytes())]).expect("database");
    let schema = generate(
        &database,
        Provenance {
            repo: String::new(),
            commit: String::new(),
            pinned_at: String::new(),
        },
    );
    let game = fake_game(&[
        (
            "events/a.txt",
            "add_namespace = test\ncountry_event = { id = test.1 immediate = { test_effect = { field = 1 field = 2 } } }\n",
        ),
        (
            "common/test_things/a.txt",
            "test_thing = { id = ONE field = 1 field = 2 }\n",
        ),
    ]);
    let (project, _documents) = load(game.path(), Vec::new());
    let (report, _resolved) = run(&schema, &project, &CheckOptions::default(), None);
    let violations: Vec<&str> = report
        .of_code(Code::CardinalityViolation)
        .map(|diagnostic| diagnostic.message.as_str())
        .collect();
    assert!(
        violations
            .iter()
            .any(|message| message.contains("field `field`")),
        "{violations:?}"
    );
    assert!(
        violations
            .iter()
            .any(|message| message.contains("test_effect")),
        "{violations:?}"
    );
    assert!(
        violations
            .iter()
            .any(|message| message.contains("test_thing")),
        "{violations:?}"
    );
}

#[test]
fn validates_complex_enum_values() {
    let Some(schema) = schema() else {
        return;
    };
    let game = fake_game(&[("common/country_tags/a.txt", "ABC = \"countries/ABC.txt\"\n")]);
    let (project, _documents) = load(game.path(), Vec::new());
    let index = build_index(&project, &schema).expect("index");
    let mut resolved = ResolvedProject::default();
    let reference = |target: &str| Reference {
        kind: RefKind::Enum(Name::new("country_tags")),
        target: Name::new(target),
        condition: Clause::default(),
        site: site(&project, "common/country_tags/a.txt"),
        count: 1,
    };
    resolved.references.push(reference("ABC"));
    let report = check(
        &project,
        &schema,
        &index,
        &resolved,
        &CheckOptions::default(),
        None,
    );
    assert!(report.diagnostics.is_empty(), "{:?}", report.diagnostics);

    let mut resolved = ResolvedProject::default();
    resolved.references.push(reference("ZZZ"));
    let report = check(
        &project,
        &schema,
        &index,
        &resolved,
        &CheckOptions::default(),
        None,
    );
    assert!(
        report
            .of_code(Code::UndefinedReference)
            .any(|diagnostic| diagnostic.message.contains("complex enum")),
        "{:?}",
        report.diagnostics
    );
}

#[test]
fn open_enums_do_not_report_unknown_values() {
    let Some(mut schema) = schema() else {
        return;
    };
    let game = fake_game(&[("events/a.txt", "add_namespace = game\n")]);
    let (project, _documents) = load(game.path(), Vec::new());
    let index = build_index(&project, &schema).expect("index");

    let mut resolved = ResolvedProject::default();
    let reference = |kind: RefKind, target: &str| Reference {
        kind,
        target: Name::new(target),
        condition: Clause::default(),
        site: site(&project, "events/a.txt"),
        count: 1,
    };
    resolved.references.push(reference(
        RefKind::Enum(Name::new("dlc")),
        "To The Bitter End",
    ));

    schema
        .enums
        .insert(Name::new("placeholder_enum"), vec![Name::new("TODO")]);
    resolved.references.push(reference(
        RefKind::Enum(Name::new("placeholder_enum")),
        "whatever",
    ));

    let report = check(
        &project,
        &schema,
        &index,
        &resolved,
        &CheckOptions::default(),
        None,
    );
    assert!(
        report.of_code(Code::UndefinedReference).next().is_none(),
        "{:?}",
        report
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.message.as_str())
            .collect::<Vec<_>>()
    );
}

/// Definitions in different files that start at the same byte offset must keep their own
/// type rule; the pre-handle implementation keyed definition types by offset alone and the
/// later file silently overwrote the earlier one.
#[test]
fn definition_types_do_not_collide_across_files() {
    let Some(schema) = schema() else {
        return;
    };
    let game = fake_game(&[
        (
            "common/national_focus/a.txt",
            "focus_tree = { id = T_ONE bogus_focus_field = 1 }\n",
        ),
        (
            "events/a.txt",
            "country_event = { id = test.1 bogus_event_field = 1 }\n",
        ),
    ]);
    let (project, _documents) = load(game.path(), Vec::new());
    let (report, _resolved) = run(&schema, &project, &CheckOptions::default(), None);
    let messages: Vec<&str> = report
        .of_code(Code::UnknownField)
        .map(|diagnostic| diagnostic.message.as_str())
        .collect();
    assert!(
        messages
            .iter()
            .any(|message| message.contains("focus_tree `T_ONE`")
                && message.contains("bogus_focus_field")),
        "{messages:?}"
    );
    assert!(
        messages
            .iter()
            .any(|message| message.contains("event `test.1`")
                && message.contains("bogus_event_field")),
        "{messages:?}"
    );
}

/// The schema-declared type names the checker resolves through `WellKnown`: a shared focus
/// satisfies a `<focus>` reference and an advisor `idea_token` satisfies a `<idea>` one.
#[test]
fn well_known_names_keep_reference_resolution() {
    let Some(schema) = schema() else {
        return;
    };
    let game = fake_game(&[
        (
            "common/ideas/a.txt",
            "ideas = {\n country = {\n  IDEA_A = { }\n }\n}\n",
        ),
        (
            "common/characters/a.txt",
            "characters = {\n TEST_char = {\n  name = \"N\"\n  advisor = { idea_token = IDEA_X }\n }\n}\n",
        ),
        (
            "common/national_focus/a.txt",
            "shared_focus = { id = SHARED_A }\n",
        ),
        (
            "events/a.txt",
            "add_namespace = test\ncountry_event = { id = test.1 immediate = { add_ideas = IDEA_X complete_national_focus = SHARED_A } }\n",
        ),
    ]);
    let (project, _documents) = load(game.path(), Vec::new());
    let (report, _resolved) = run(&schema, &project, &CheckOptions::default(), None);
    let undefined: Vec<&str> = report
        .of_code(Code::UndefinedReference)
        .map(|diagnostic| diagnostic.message.as_str())
        .collect();
    assert!(undefined.is_empty(), "{undefined:?}");
}
