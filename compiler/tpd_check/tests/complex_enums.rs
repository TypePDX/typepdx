//! Complex enum reference validation through project-extracted values.

use std::fs;
use std::path::Path;

use tpd_check::{CheckOptions, Code, check};
use tpd_config::{CwtDatabase, Provenance, Schema, generate};
use tpd_index::build as build_index;
use tpd_project::Clause;
use tpd_project::{MapEnvironment, Project, ProjectRequest, load_project_with_env};
use tpd_resolve::{RefKind, Reference, ResolvedProject};
use tpd_span::{FileSpan, Name, Span};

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

fn site(project: &Project, relative: &str) -> FileSpan {
    let id = project
        .files()
        .id(relative)
        .unwrap_or_else(|| panic!("missing file `{relative}`"));
    FileSpan::new(id, Span::new(0, 1))
}

fn reference(kind: RefKind, target: &str, site: FileSpan) -> Reference {
    Reference {
        kind,
        target: Name::new(target),
        condition: Clause::default(),
        site,
        count: 1,
    }
}

/// `map/continent.txt` declares the continents, so both enums must validate against the
/// files' own contents instead of the content type living in the same directory.
#[test]
fn extracted_values_suppress_the_path_type_guess() {
    let Some(schema) = real_schema() else {
        return;
    };
    let game = fake_game(&[
        (
            "map/strategicregions/1-a.txt",
            "strategic_region = {\n id = 1\n name = \"REGION_1\"\n provinces = {\n  10 20\n }\n}\n",
        ),
        ("map/continent.txt", "continents = {\n europe\n asia\n}\n"),
    ]);
    let (project, _documents) = load(game.path());
    let index = build_index(&project, &schema).expect("index");
    let location = site(&project, "map/continent.txt");
    let mut resolved = ResolvedProject::default();
    // `10` is a province, not a strategic region id; `europe` is not a content type name.
    resolved.references.push(reference(
        RefKind::Enum(Name::new("provinces")),
        "10",
        location,
    ));
    resolved.references.push(reference(
        RefKind::Enum(Name::new("continents")),
        "europe",
        location,
    ));
    let report = check(
        &project,
        &schema,
        &index,
        &resolved,
        &CheckOptions::default(),
        None,
    );
    let messages: Vec<&str> = report
        .of_code(Code::UndefinedReference)
        .map(|diagnostic| diagnostic.message.as_str())
        .collect();
    assert!(messages.is_empty(), "{messages:?}");
}

#[test]
fn reports_values_missing_from_the_extracted_set() {
    let Some(schema) = real_schema() else {
        return;
    };
    let game = fake_game(&[
        (
            "map/strategicregions/1-a.txt",
            "strategic_region = {\n id = 1\n name = \"REGION_1\"\n provinces = {\n  10 20\n }\n}\n",
        ),
        ("map/continent.txt", "continents = {\n europe\n asia\n}\n"),
    ]);
    let (project, _documents) = load(game.path());
    let index = build_index(&project, &schema).expect("index");
    let location = site(&project, "map/continent.txt");
    let mut resolved = ResolvedProject::default();
    // `1` is a strategic region id, not a province declared by any region.
    resolved.references.push(reference(
        RefKind::Enum(Name::new("provinces")),
        "1",
        location,
    ));
    resolved.references.push(reference(
        RefKind::Enum(Name::new("continents")),
        "atlantis",
        location,
    ));
    let report = check(
        &project,
        &schema,
        &index,
        &resolved,
        &CheckOptions::default(),
        None,
    );
    let messages: Vec<&str> = report
        .of_code(Code::UndefinedReference)
        .map(|diagnostic| diagnostic.message.as_str())
        .collect();
    assert!(
        messages
            .iter()
            .any(|message| message.contains("`1`") && message.contains("provinces")),
        "{messages:?}"
    );
    assert!(
        messages
            .iter()
            .any(|message| message.contains("`atlantis`") && message.contains("continents")),
        "{messages:?}"
    );
}

/// Hand-built schemas that predate the extraction data keep working through the
/// path-to-content-type fallback.
#[test]
fn falls_back_to_the_indexed_content_type_without_extractable_values() {
    let schema = schema_from(
        "types = {\n type[widget] = {\n  path = \"game/common/widgets\"\n  name_field = \"id\"\n }\n}\nenums = {\n complex_enum[widgets] = {\n  path = \"game/common/widgets\"\n }\n}\n",
    );
    let game = fake_game(&[(
        "common/widgets/a.txt",
        "widget = {\n id = W_ONE\n}\nwidget = {\n id = W_TWO\n}\n",
    )]);
    let (project, _documents) = load(game.path());
    let index = build_index(&project, &schema).expect("index");
    assert!(
        index.complex_enum_values.is_empty(),
        "the definition has no name rule, so the index must not guess values"
    );
    let location = site(&project, "common/widgets/a.txt");
    let mut resolved = ResolvedProject::default();
    resolved.references.push(reference(
        RefKind::Enum(Name::new("widgets")),
        "W_ONE",
        location,
    ));
    resolved.references.push(reference(
        RefKind::Enum(Name::new("widgets")),
        "W_MISSING",
        location,
    ));
    let report = check(
        &project,
        &schema,
        &index,
        &resolved,
        &CheckOptions::default(),
        None,
    );
    let messages: Vec<&str> = report
        .of_code(Code::UndefinedReference)
        .map(|diagnostic| diagnostic.message.as_str())
        .collect();
    assert!(
        !messages.iter().any(|message| message.contains("W_ONE")),
        "{messages:?}"
    );
    assert!(
        messages
            .iter()
            .any(|message| message.contains("W_MISSING") && message.contains("widgets")),
        "{messages:?}"
    );
}

/// Mods add country tags containing digits (`D01`, ...); they must still be recognised as a
/// tag set so case-insensitive matches and run-time tag expressions are accepted, while a
/// three-letter tag missing from the set stays reported.
#[test]
fn digit_bearing_mod_tags_keep_the_tag_set_recognition() {
    let Some(schema) = real_schema() else {
        return;
    };
    let game = fake_game(&[
        (
            "common/country_tags/00_tags.txt",
            "PAN = \"countries/Panama.txt\"\nD01 = \"countries/D01.txt\"\nD02 = \"countries/D02.txt\"\nSOV = \"countries/Soviet.txt\"\n",
        ),
        ("history/countries/PAN - Panama.txt", ""),
        ("history/countries/D01 - Dynamic.txt", ""),
        ("history/countries/D02 - Dynamic.txt", ""),
        ("history/countries/SOV - Soviet.txt", ""),
    ]);
    let (project, _documents) = load(game.path());
    let index = build_index(&project, &schema).expect("index");
    let location = site(&project, "common/country_tags/00_tags.txt");
    let mut resolved = ResolvedProject::default();
    for target in ["pan", "occupied_country", "random_country"] {
        resolved.references.push(reference(
            RefKind::Enum(Name::new("country_tags")),
            target,
            location,
        ));
    }
    resolved.references.push(reference(
        RefKind::Enum(Name::new("country_tags")),
        "ZZZ",
        location,
    ));
    let report = check(
        &project,
        &schema,
        &index,
        &resolved,
        &CheckOptions::default(),
        None,
    );
    let messages: Vec<&str> = report
        .of_code(Code::UndefinedReference)
        .map(|diagnostic| diagnostic.message.as_str())
        .collect();
    assert!(
        !messages.iter().any(|message| message.contains("`pan`")
            || message.contains("`occupied_country`")
            || message.contains("`random_country`")),
        "{messages:?}"
    );
    assert!(
        messages
            .iter()
            .any(|message| message.contains("`ZZZ`") && message.contains("country_tags")),
        "{messages:?}"
    );
}
