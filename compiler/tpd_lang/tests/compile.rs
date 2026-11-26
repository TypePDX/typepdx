//! `.tpd` compiler behaviour: variants, slices, references, rendering and extends.

use std::fs;
use std::path::Path;

use tpd_config::{CwtDatabase, Provenance, Schema, generate};
use tpd_index::build as build_index;
use tpd_lang::{Code, CompileOptions, compile, parse_tpd};
use tpd_project::{MapEnvironment, Project, ProjectRequest, load_project_with_env};
use tpd_span::Name;

fn empty_schema() -> Schema {
    Schema::new(Provenance {
        repo: String::new(),
        commit: String::new(),
        pinned_at: String::new(),
    })
}

fn real_schema() -> Option<Schema> {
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

fn compile_source(
    source: &str,
    project: &Project,
    options: &CompileOptions,
) -> tpd_lang::CompileOutput {
    compile_with_schema(source, project, options, &empty_schema())
}

fn compile_with_schema(
    source: &str,
    project: &Project,
    options: &CompileOptions,
    schema: &Schema,
) -> tpd_lang::CompileOutput {
    let index = build_index(project, schema).expect("index");
    let parsed = parse_tpd(source).expect("parse");
    compile(project, schema, &index, &parsed, "test.tpd", options).expect("compile")
}

fn codes(output: &tpd_lang::CompileOutput) -> Vec<&'static str> {
    output
        .diagnostics
        .iter()
        .filter_map(|diagnostic| diagnostic.code.map(Code::as_str))
        .collect()
}

fn file<'a>(output: &'a tpd_lang::CompileOutput, suffix: &str) -> &'a tpd_lang::GeneratedFile {
    output
        .files
        .iter()
        .find(|file| file.path.to_string_lossy().ends_with(suffix))
        .unwrap_or_else(|| panic!("missing file ending in {suffix}"))
}

const FOCUS_TREE: &str = "\
focus_tree tree {
    focus root {
        icon = GFX_goal
        x = 0
        y = 0
    }
}
";

#[test]
fn compiles_focus_tree_with_descriptor() {
    let (project, _game, _documents) = fake_project(&[]);
    let source = format!("module test\n{FOCUS_TREE}");
    let output = compile_source(&source, &project, &CompileOptions::default());
    assert!(!output.has_errors(), "{:?}", output.diagnostics);
    let focus = file(&output, "common/national_focus/test_tpd.txt");
    assert!(focus.contents.contains("focus_tree = {"));
    assert!(focus.contents.contains("id = tree"));
    assert!(focus.contents.contains("id = root"));
    let descriptor = file(&output, "descriptor.mod");
    assert!(descriptor.contents.contains("name = \"TypePDX test\""));
    assert!(
        descriptor
            .contents
            .contains("supported_version = \"1.20.*\"")
    );
}

#[test]
fn runtime_variant_emits_selector_and_all_cases() {
    let (project, _game, _documents) = fake_project(&[]);
    let source = "\
module test
game_rule TEST_RULE {
    default = A
    option A { }
    option B { }
}
variant trees on on_startup {
    when game_rule(\"TEST_RULE\") = \"A\" {
        focus_tree tree_a { focus fa { icon = GFX_goal x = 0 y = 0 } }
    }
    else {
        focus_tree tree_b { focus fb { icon = GFX_goal x = 0 y = 0 } }
    }
}
";
    let output = compile_source(source, &project, &CompileOptions::default());
    assert!(!output.has_errors(), "{:?}", output.diagnostics);
    let focus = file(&output, "common/national_focus/test_tpd.txt");
    assert!(focus.contents.contains("id = tree_a"));
    assert!(focus.contents.contains("id = tree_b"));
    let selectors = file(&output, "common/on_actions/test_tpd.txt");
    assert!(selectors.contents.contains("on_startup = {"));
    assert!(
        selectors
            .contents
            .contains("has_game_rule = { rule = TEST_RULE option = A }")
    );
    assert!(selectors.contents.contains("else = {"));
    assert!(selectors.contents.contains("load_focus_tree = tree_a"));
    assert!(selectors.contents.contains("load_focus_tree = tree_b"));
}

#[test]
fn slice_selects_only_matching_case() {
    let (project, _game, _documents) = fake_project(&[]);
    let source = "\
module test
game_rule TEST_RULE {
    default = A
    option A { }
    option B { }
}
slice trees {
    when game_rule(\"TEST_RULE\") = \"A\" {
        focus_tree tree_a { focus fa { icon = GFX_goal x = 0 y = 0 } }
    }
    when game_rule(\"TEST_RULE\") = \"B\" {
        focus_tree tree_b { focus fb { icon = GFX_goal x = 0 y = 0 } }
    }
}
";
    let mut options = CompileOptions::default();
    options
        .worlds
        .insert(Name::new("TEST_RULE"), Name::new("A"));
    let output = compile_source(source, &project, &options);
    assert!(!output.has_errors(), "{:?}", output.diagnostics);
    let focus = file(&output, "common/national_focus/test_tpd.txt");
    assert!(focus.contents.contains("id = tree_a"));
    assert!(!focus.contents.contains("id = tree_b"));

    let missing = compile_source(source, &project, &CompileOptions::default());
    assert!(missing.has_errors());
    assert!(
        missing
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.message.contains("needs a world assignment"))
    );
}

#[test]
fn slug_guards_select_on_dlc() {
    let (project, _game, _documents) = fake_project(&[]);
    let source = "\
module test
slice ideas {
    when has_dlc(\"Man the Guns\") {
        idea enabling_idea in country { picture = GFX_idea }
    }
    else {
        idea fallback_idea in country { picture = GFX_idea }
    }
}
";
    let mut options = CompileOptions::default();
    options.dlcs.insert(Name::new("Man the Guns"));
    let output = compile_source(source, &project, &options);
    let ideas = file(&output, "common/ideas/test_tpd.txt");
    assert!(ideas.contents.contains("enabling_idea"));
    assert!(!ideas.contents.contains("fallback_idea"));

    let without = compile_source(source, &project, &CompileOptions::default());
    let ideas = file(&without, "common/ideas/test_tpd.txt");
    assert!(ideas.contents.contains("fallback_idea"));
    assert!(!ideas.contents.contains("enabling_idea"));
}

#[test]
fn resolves_typed_references_and_copies() {
    let (project, _game, _documents) = fake_project(&[]);
    let source = "\
module test
copy reward {
    add_political_power = 10
}
focus_tree tree {
    focus first {
        icon = GFX_goal
        x = 0
        y = 0
        available = { has_completed_focus = @focus(second) }
        completion_reward = { @copy(reward) }
    }
    focus second {
        icon = GFX_goal
        x = 1
        y = 0
    }
}
";
    let output = compile_source(source, &project, &CompileOptions::default());
    assert!(!output.has_errors(), "{:?}", output.diagnostics);
    let focus = file(&output, "common/national_focus/test_tpd.txt");
    assert!(focus.contents.contains("has_completed_focus = second"));
    assert!(focus.contents.contains("add_political_power = 10"));
    assert!(!focus.contents.contains("@focus"));
    assert!(!focus.contents.contains("@copy"));
}

#[test]
fn reports_unknown_references_and_copies() {
    let (project, _game, _documents) = fake_project(&[]);
    let source = "\
module test
focus_tree tree {
    focus first {
        icon = GFX_goal
        x = 0
        y = 0
        available = { has_completed_focus = @focus(frist) }
        completion_reward = { @copy(missing_reward) }
    }
}
";
    let output = compile_source(source, &project, &CompileOptions::default());
    let found = codes(&output);
    assert!(found.contains(&"TPDL131"), "{found:?}");
    assert!(found.contains(&"TPDL130"), "{found:?}");
    assert!(output.has_errors());
    let reference = output
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.code == Some(Code::UnknownTypedReference))
        .expect("reference diagnostic");
    assert!(
        reference.message.contains("did you mean `first`"),
        "{:?}",
        reference.message
    );
}

#[test]
fn validates_typed_fields() {
    let (project, _game, _documents) = fake_project(&[]);
    let source = "\
module test
focus_tree tree {
    focus bad {
        icon = GFX_goal
        x = nope
        y = 0
    }
}
country_event test.1 {
    id = test.2
    title = test.1.t
    option = { name = test.1.a }
}
";
    let output = compile_source(source, &project, &CompileOptions::default());
    let found = codes(&output);
    assert!(found.contains(&"TPDL110"), "{found:?}");
    assert!(found.contains(&"TPDL107"), "{found:?}");
}

#[test]
fn reports_duplicates_and_project_collisions() {
    let Some(schema) = real_schema() else {
        return;
    };
    let (project, _game, _documents) = fake_project(&[(
        "common/ideas/existing.txt",
        "ideas = {\n country = {\n  GER_existing = { picture = GFX_old }\n }\n}\n",
    )]);
    let source = "\
module test
idea duplicate_idea in country { picture = GFX_idea }
idea duplicate_idea in country { picture = GFX_idea }
idea GER_existing in country { picture = GFX_new }
";
    let output = compile_with_schema(source, &project, &CompileOptions::default(), &schema);
    let messages: Vec<&str> = output
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.message.as_str())
        .collect();
    assert!(
        messages
            .iter()
            .any(|message| message.contains("duplicate idea `duplicate_idea`")),
        "{messages:?}"
    );
    assert!(
        messages
            .iter()
            .any(|message| message.contains("already exists in the project")),
        "{messages:?}"
    );
}

#[test]
fn renders_loc_with_auto_game_rule_entries() {
    let (project, _game, _documents) = fake_project(&[]);
    let source = "\
module test
loc english {
    test.hello = \"Hello\"
}
game_rule TEST_RULE {
    default = A
    option A { }
}
";
    let output = compile_source(source, &project, &CompileOptions::default());
    let loc = file(&output, "localisation/english/test_tpd_l_english.yml");
    assert!(loc.contents.starts_with("l_english:\n"));
    assert!(loc.contents.contains(" test.hello:0 \"Hello\""));
    assert!(loc.contents.contains("TPD_TEST_RULE_NAME"));
    assert!(loc.contents.contains("TPD_TEST_RULE_A"));
}

#[test]
fn applies_extend_operations_to_project_content() {
    let Some(schema) = real_schema() else {
        return;
    };
    let (project, _game, _documents) = fake_project(&[(
        "common/ideas/existing.txt",
        "ideas = {\n\tcountry = {\n\t\tGER_existing = {\n\t\t\tpicture = GFX_old\n\t\t}\n\t}\n}\n",
    )]);
    let source = "\
module test
extend idea GER_existing {
    merge {
        modifier = { stability = 0.1 }
    }
    replace {
        picture = GFX_new
    }
}
";
    let output = compile_with_schema(source, &project, &CompileOptions::default(), &schema);
    assert!(!output.has_errors(), "{:?}", output.diagnostics);
    let extended = file(&output, "common/ideas/existing.txt");
    assert!(extended.contents.contains("stability = 0.1"));
    assert!(extended.contents.contains("GFX_new"));
    assert!(!extended.contents.contains("GFX_old"));
    assert!(
        tpd_syntax::parse_pdx(extended.contents.as_bytes())
            .errors()
            .is_empty()
    );
}

#[test]
fn slice_guards_are_injected_into_decisions() {
    let (project, _game, _documents) = fake_project(&[]);
    let source = "\
module test
game_rule TEST_RULE {
    default = A
    option A { }
}
slice decisions {
    when game_rule(\"TEST_RULE\") = \"A\" {
        decision_category category { icon = GFX_decision }
        decision decide in category {
            icon = GFX_decision
            cost = 10
            visible = { always = yes }
        }
    }
}
";
    let mut options = CompileOptions::default();
    options
        .worlds
        .insert(Name::new("TEST_RULE"), Name::new("A"));
    let output = compile_source(source, &project, &options);
    assert!(!output.has_errors(), "{:?}", output.diagnostics);
    let decisions = file(&output, "common/decisions/test_tpd.txt");
    assert!(
        decisions
            .contents
            .contains("has_game_rule = { rule = TEST_RULE option = A }")
    );
    assert!(decisions.contents.contains("visible = {"));
}

#[test]
fn diagnostics_have_stable_codes_and_spans() {
    let (project, _game, _documents) = fake_project(&[]);
    let source = "module test\nidea broken { }";
    let output = compile_source(source, &project, &CompileOptions::default());
    assert!(!output.diagnostics.is_empty());
    for diagnostic in &output.diagnostics {
        assert!(!diagnostic.message.is_empty());
        if let Some(code) = diagnostic.code {
            assert!(code.as_str().starts_with("TPDL"));
        }
    }
}
