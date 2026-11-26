//! Complex enum references must skip run-time expression targets (`TAG.variable`,
//! `constant:path`, `<state>.owner`, ...) while still validating plain enum values.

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
fn enum_references_skip_expression_targets() {
    let schema = schema();
    let (project, _game, _documents) = fake_game(&[
        ("common/country_tags/tags.txt", "GER = yes\nENG = yes\n"),
        (
            "common/scripted_triggers/test.txt",
            "my_trigger = { tag_field = 66.owner tag_field = FRA tag_field = ENG }\n",
        ),
    ]);
    let report = run(&schema, &project);
    let references: Vec<&str> = report
        .of_code(tpd_check::Code::UndefinedReference)
        .map(|diagnostic| diagnostic.message.as_str())
        .collect();
    assert!(
        !references
            .iter()
            .any(|message| message.contains("66.owner")),
        "expression target must be skipped: {references:?}"
    );
    assert!(
        !references.iter().any(|message| message.contains("ENG")),
        "declared enum value must be accepted: {references:?}"
    );
    assert!(
        references.iter().any(|message| message.contains("FRA")),
        "unknown enum value must be reported: {references:?}"
    );
}
