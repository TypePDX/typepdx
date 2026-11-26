//! Complex enum values and numeric rules tolerate the engine's run-time forms.

use std::fs;
use std::path::Path;

use tpd_check::{CheckOptions, CheckReport, check};
use tpd_config::{CwtDatabase, Provenance, Schema, generate};
use tpd_index::build as build_index;
use tpd_project::{MapEnvironment, Project, ProjectRequest, load_project_with_env};
use tpd_resolve::resolve_project;
use tpd_span::Name;

fn schema() -> Schema {
    let config = "\
types = { }
enums = {
	complex_enum[tags] = {
		path = \"game/common/country_tags\"
		start_from_root = yes
		name = {
			enum_name = scalar
		}
	}
}
alias[trigger:tag_field] = enum[tags]
alias[trigger:num_block] = {
	num_field = int
}
";
    let database =
        CwtDatabase::from_sources(&[(Name::new("test.cwt"), config.as_bytes())]).expect("database");
    generate(
        &database,
        Provenance {
            repo: String::new(),
            commit: String::new(),
            pinned_at: String::new(),
        },
    )
}

fn write(path: &Path, contents: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create dirs");
    }
    fs::write(path, contents).expect("write");
}

fn fake_game(files: &[(&str, &str)]) -> (Project, tempfile::TempDir, tempfile::TempDir) {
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

fn run(schema: &Schema, project: &Project) -> CheckReport {
    let index = build_index(project, schema).expect("index");
    let resolved = resolve_project(project, schema, &index).expect("resolve");
    check(
        project,
        schema,
        &index,
        &resolved,
        &CheckOptions::default(),
        None,
    )
}

#[test]
fn tag_values_are_case_insensitive_and_accept_expressions() {
    let schema = schema();
    let (project, _game, _documents) = fake_game(&[
        ("common/country_tags/tags.txt", "GER = yes\nENG = yes\n"),
        (
            "common/scripted_triggers/test.txt",
            "my_trigger = { tag_field = ger tag_field = occupied_country tag_field = ROOT.saved tag_field = XYZ }\n",
        ),
    ]);
    let report = run(&schema, &project);
    let messages: Vec<&str> = report
        .of_code(tpd_check::Code::UndefinedReference)
        .map(|diagnostic| diagnostic.message.as_str())
        .collect();
    assert!(
        !messages.iter().any(|message| message.contains("`ger`")),
        "tag values are case-insensitive: {messages:?}"
    );
    assert!(
        !messages
            .iter()
            .any(|message| message.contains("occupied_country")),
        "saved event targets are run-time values: {messages:?}"
    );
    assert!(
        !messages
            .iter()
            .any(|message| message.contains("ROOT.saved")),
        "dotted scope expressions are run-time values: {messages:?}"
    );
    assert!(
        messages.iter().any(|message| message.contains("XYZ")),
        "a non-matching three-letter tag is still reported: {messages:?}"
    );
}

#[test]
fn integer_fields_accept_fractional_numerals() {
    let schema = schema();
    let (project, _game, _documents) = fake_game(&[(
        "common/scripted_triggers/test.txt",
        "my_trigger = { num_block = { num_field = 12.5 num_field = not_a_number } }\n",
    )]);
    let report = run(&schema, &project);
    let messages: Vec<&str> = report
        .of_code(tpd_check::Code::ValueType)
        .map(|diagnostic| diagnostic.message.as_str())
        .collect();
    assert!(
        !messages.iter().any(|message| message.contains("12.5")),
        "fractional numeric literals are accepted for integer fields: {messages:?}"
    );
    assert!(
        messages
            .iter()
            .any(|message| message.contains("not_a_number")),
        "non-numeric values are still reported: {messages:?}"
    );
}
#[test]
fn static_enums_accept_project_defined_names() {
    let config = "\
types = {
	type[thing] = {
		path = \"game/common/things\"
	}
}
enums = {
	enum[vals] = { alpha }
}
alias[trigger:enum_field] = enum[vals]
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
    let (project, _game, _documents) = fake_game(&[
        ("common/things/a.txt", "beta = { }\n"),
        (
            "common/scripted_triggers/test.txt",
            "my_trigger = { enum_field = beta enum_field = gamma }\n",
        ),
    ]);
    let report = run(&schema, &project);
    let messages: Vec<&str> = report
        .of_code(tpd_check::Code::UndefinedReference)
        .map(|diagnostic| diagnostic.message.as_str())
        .collect();
    assert!(
        !messages.iter().any(|message| message.contains("`beta`")),
        "a project-defined name is a valid enum value: {messages:?}"
    );
    assert!(
        messages.iter().any(|message| message.contains("gamma")),
        "a name nothing defines is still reported: {messages:?}"
    );
}
