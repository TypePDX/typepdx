//! Shape reference extraction: literal alternatives beside typed ones must not produce a
//! content reference (for example `field = no` beside `field = enum[vals]`).

use std::fs;
use std::path::Path;

use tpd_config::{CwtDatabase, Provenance, Schema, generate};
use tpd_index::build as build_index;
use tpd_project::{MapEnvironment, Project, ProjectRequest, load_project_with_env};
use tpd_resolve::{RefKind, ResolvedProject, resolve_project};
use tpd_span::Name;

fn schema() -> Schema {
    let config = "\
types = { }
enums = {
	enum[vals] = {
		alpha
		beta
	}
}
alias[effect:my_effect] = {
	field = enum[vals]
	field = no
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

fn enum_targets(resolved: &ResolvedProject, enum_name: &str) -> Vec<String> {
    resolved
        .references
        .iter()
        .filter(|reference| match &reference.kind {
            RefKind::Enum(name) => name.as_str() == enum_name,
            _ => false,
        })
        .map(|reference| reference.target.to_string())
        .collect()
}

#[test]
fn literal_alternative_is_not_a_typed_reference() {
    let schema = schema();
    let (project, _game, _documents) = fake_project(&[(
        "common/scripted_effects/test.txt",
        "my_effect = { field = no }\nmy_effect = { field = alpha }\n",
    )]);
    let resolved = resolve(&schema, &project);
    let targets = enum_targets(&resolved, "vals");
    assert!(
        !targets.iter().any(|target| target == "no"),
        "`no` is a literal alternative, not an enum value: {targets:?}"
    );
    assert!(
        targets.iter().any(|target| target == "alpha"),
        "typed alternative must still produce a reference: {targets:?}"
    );
}
