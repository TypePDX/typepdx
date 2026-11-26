//! Complex enum extraction from the project files their schema definitions select.

use std::fs;
use std::path::Path;

use tpd_config::{CwtDatabase, Provenance, Schema, generate};
use tpd_index::build;
use tpd_project::{
    MapEnvironment, ProcessEnvironment, Project, ProjectRequest, load_project_with_env,
};
use tpd_span::Name;

fn repo_root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn test_provenance() -> Provenance {
    Provenance {
        repo: String::new(),
        commit: String::new(),
        pinned_at: String::new(),
    }
}

fn real_schema() -> Option<Schema> {
    let root = repo_root().join("third_party/cwtools-hoi4-config/Config");
    if !root.is_dir() {
        eprintln!("skipping: CWTools submodule not checked out");
        return None;
    }
    let database = CwtDatabase::load_dir(&root).expect("load CWTools config");
    Some(generate(&database, test_provenance()))
}

/// Generates a schema from an inline CWTools config fragment.
fn schema_from(config: &str) -> Schema {
    let database = CwtDatabase::from_sources(&[(Name::new("test.cwt"), config.as_bytes())])
        .expect("parse test config");
    generate(&database, test_provenance())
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
    fs::write(path, contents).expect("write file");
}

fn values(database: &tpd_index::ContentDb, enum_name: &str) -> Vec<String> {
    database
        .complex_enum_values
        .get(enum_name)
        .map(|values| {
            values
                .iter()
                .map(|value| value.as_str().to_owned())
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn extracts_provinces_and_continents_from_real_schema() {
    let Some(schema) = real_schema() else {
        return;
    };
    let (project, _game, _documents) = fake_project(&[
        (
            "map/strategicregions/1-a.txt",
            "strategic_region = {\n id = 1\n name = \"REGION_1\"\n provinces = {\n  10 20 30\n }\n}\n",
        ),
        (
            "map/strategicregions/2-b.txt",
            "strategic_region = {\n id = 2\n name = \"REGION_2\"\n provinces = {\n  40 50\n }\n}\n",
        ),
        ("map/continent.txt", "continents = {\n europe\n asia\n}\n"),
        // The enum names `continent.txt` exactly; other files in the same directory must
        // not contribute values.
        ("map/other.txt", "continents = {\n atlantis\n}\n"),
    ]);
    let database = build(&project, &schema).expect("index");
    assert_eq!(
        values(&database, "provinces"),
        ["10", "20", "30", "40", "50"]
    );
    assert_eq!(values(&database, "continents"), ["asia", "europe"]);
}

#[test]
fn extracts_values_through_a_wildcard_key_rule() {
    let schema = schema_from(
        "enums = {\n complex_enum[groups] = {\n  path = \"game/common/groups\"\n  name = {\n   scalar = {\n    enum_name = {\n    }\n   }\n  }\n }\n}\n",
    );
    let (project, _game, _documents) = fake_project(&[
        (
            "common/groups/a.txt",
            "categories = {\n group_a = {\n  FIRST = { }\n  SECOND = { }\n }\n}\n",
        ),
        // The default extension is `.txt`; another extension must not be parsed.
        (
            "common/groups/b.gfx",
            "categories = { group_a = { SKIPPED = { } } }\n",
        ),
    ]);
    let database = build(&project, &schema).expect("index");
    assert_eq!(values(&database, "groups"), ["FIRST", "SECOND"]);
}

#[test]
fn extracts_statement_keys_at_a_root_placeholder() {
    let schema = schema_from(
        "enums = {\n complex_enum[tags] = {\n  path = \"game/common/tags\"\n  start_from_root = yes\n  name = {\n   enum_name = scalar\n  }\n }\n}\n",
    );
    let (project, _game, _documents) = fake_project(&[(
        "common/tags/a.txt",
        "GER = \"countries/Germany.txt\"\nENG = \"countries/United Kingdom.txt\"\n@CONST = 5\n",
    )]);
    let database = build(&project, &schema).expect("index");
    assert_eq!(values(&database, "tags"), ["ENG", "GER"]);
}

#[test]
fn skips_definitions_without_a_rule_or_path() {
    let schema = schema_from(
        "enums = {\n complex_enum[no_rule] = {\n  path = \"game/common/no_rule\"\n }\n complex_enum[no_path] = {\n  name = {\n   enum_name\n  }\n }\n}\n",
    );
    let (project, _game, _documents) = fake_project(&[
        ("common/no_rule/a.txt", "things = {\n A\n B\n}\n"),
        ("common/no_path/a.txt", "things = {\n C\n}\n"),
    ]);
    let database = build(&project, &schema).expect("index");
    assert!(database.complex_enum_values.is_empty());
}

#[test]
fn extracts_complex_enums_from_a_real_game() {
    let Some(schema) = real_schema() else {
        return;
    };
    let Some(game) = tpd_project::discover_game_install(&ProcessEnvironment) else {
        eprintln!("skipping: no Hearts of Iron IV install found");
        return;
    };
    let request = ProjectRequest {
        game_dir: Some(game.root.clone()),
        mod_paths: Vec::new(),
        load_enabled_mods: false,
        documents_dir: None,
    };
    let project = load_project_with_env(&request, &MapEnvironment::new()).expect("project");
    let database = build(&project, &schema).expect("index real game");
    for (enum_name, values) in &database.complex_enum_values {
        eprintln!("complex enum {enum_name}: {} value(s)", values.len());
    }
    let provinces = values(&database, "provinces");
    let continents = values(&database, "continents");
    assert!(provinces.len() > 1_000, "provinces: {}", provinces.len());
    assert!(
        continents.iter().any(|value| value == "europe"),
        "continents: {continents:?}"
    );
}
