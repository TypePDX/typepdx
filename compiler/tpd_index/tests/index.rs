//! Content extraction from synthetic and real projects.

use std::fs;
use std::path::Path;

use tpd_config::{Provenance, Schema, generate};
use tpd_index::{build, supports_type};
use tpd_project::{
    MapEnvironment, ProcessEnvironment, Project, ProjectRequest, load_project_with_env,
};

fn repo_root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn real_schema() -> Option<Schema> {
    let root = repo_root().join("third_party/cwtools-hoi4-config/Config");
    if !root.is_dir() {
        eprintln!("skipping: CWTools submodule not checked out");
        return None;
    }
    let database = tpd_config::CwtDatabase::load_dir(&root).expect("load CWTools config");
    Some(generate(
        &database,
        Provenance {
            repo: "https://github.com/cwtools/cwtools-hoi4-config".to_owned(),
            commit: "test".to_owned(),
            pinned_at: "test".to_owned(),
        },
    ))
}

fn empty_schema() -> Schema {
    Schema::new(Provenance {
        repo: String::new(),
        commit: String::new(),
        pinned_at: String::new(),
    })
}

fn write(path: &Path, contents: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create dirs");
    }
    fs::write(path, contents).expect("write file");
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

#[test]
fn extracts_common_content_types() {
    let Some(schema) = real_schema() else {
        return;
    };
    let (project, _game, _documents) = fake_project(&[
        (
            "common/national_focus/a.txt",
            "focus_tree = {\n id = test_tree\n focus = { id = TEST_a }\n focus = { id = TEST_b }\n}\n",
        ),
        (
            "events/a.txt",
            "add_namespace = test\ncountry_event = { id = test.1 }\n",
        ),
        (
            "common/ideas/a.txt",
            "ideas = {\n country = {\n  test_idea_a = { }\n  test_idea_b = { }\n }\n}\n",
        ),
        (
            "common/characters/a.txt",
            "characters = {\n TEST_char = { name = x }\n}\n",
        ),
        (
            "common/decisions/a.txt",
            "TEST_category = {\n TEST_decision = { }\n}\n",
        ),
        (
            "history/states/1.txt",
            "state = {\n id = 1\n name = \"Test State\"\n}\n",
        ),
    ]);
    let database = build(&project, &schema).expect("index");
    assert_eq!(database.count("focus_tree"), 1);
    assert_eq!(database.count("focus"), 2);
    assert_eq!(database.count("event"), 1);
    assert_eq!(database.count("idea"), 2);
    assert_eq!(database.count("character"), 1);
    assert_eq!(database.count("decision"), 1);
    assert_eq!(database.count("state"), 1);
    assert!(database.duplicates.is_empty());
    assert!(database.stats.files_parsed >= 6);
}

#[test]
fn keeps_atom_tags_and_advisor_idea_tokens() {
    let Some(schema) = real_schema() else {
        return;
    };
    let (project, _game, _documents) = fake_project(&[
        (
            "common/characters/a.txt",
            "characters = {\n TEST_char = {\n  advisor = { idea_token = TEST_advisor }\n }\n}\n",
        ),
        (
            "common/ideas/a.txt",
            "ideas = {\n country = {\n  designer = yes\n  TEST_static_idea = { }\n }\n}\n",
        ),
        ("common/country_tags/a.txt", "TST = \"countries/TST.txt\"\n"),
    ]);
    let database = build(&project, &schema).expect("index");
    assert_eq!(database.count("idea"), 1);
    assert!(database.contains("idea", "TEST_static_idea"));
    assert!(database.contains("advisor_idea", "TEST_advisor"));
    assert_eq!(database.count("country_tag_file"), 1);
    assert!(database.contains("country_tag_file", "TST"));
    assert!(database.duplicates.is_empty());
}

#[test]
fn indexes_localisation_gfx_and_event_namespaces() {
    let Some(schema) = real_schema() else {
        return;
    };
    let (project, _game, _documents) = fake_project(&[
        (
            "localisation/english/a_l_english.yml",
            "l_english:\n TEST_LOC_KEY:0 \"text\"\n",
        ),
        (
            "interface/a.gfx",
            "spriteTypes = {\n spriteType = {\n  name = GFX_TEST_SPRITE\n  texturefile = \"gfx/test.dds\"\n }\n}\n",
        ),
        (
            "events/a.txt",
            "add_namespace = TEST_NAMESPACE\ncountry_event = { id = TEST_NAMESPACE.1 }\n",
        ),
    ]);
    let database = build(&project, &schema).expect("index");
    assert!(database.contains("localisation", "TEST_LOC_KEY"));
    assert!(database.contains("gfx", "GFX_TEST_SPRITE"));
    assert!(database.contains("event_namespace", "TEST_NAMESPACE"));
    // Only the event file is PDX script; localisation and gfx parses are resource scans.
    assert_eq!(database.stats.files_parsed, 1);
}

#[test]
fn detects_duplicate_definitions() {
    let Some(schema) = real_schema() else {
        return;
    };
    let (project, _game, _documents) = fake_project(&[
        (
            "common/national_focus/a.txt",
            "focus_tree = {\n id = tree_a\n focus = { id = DUP }\n}\n",
        ),
        (
            "common/national_focus/b.txt",
            "focus_tree = {\n id = tree_b\n focus = { id = DUP }\n}\n",
        ),
    ]);
    let database = build(&project, &schema).expect("index");
    assert_eq!(database.duplicates.len(), 1);
    assert_eq!(database.duplicates[0].name.as_str(), "DUP");
    assert_eq!(database.duplicates[0].type_name.as_str(), "focus");
}

#[test]
fn records_definition_spans() {
    let Some(schema) = real_schema() else {
        return;
    };
    let (project, _game, _documents) = fake_project(&[(
        "common/national_focus/a.txt",
        "focus_tree = { id = test_tree }\n",
    )]);
    let database = build(&project, &schema).expect("index");
    let tree = database.symbols_of("focus_tree").expect("focus_tree");
    let locations = tree.get("test_tree").expect("test_tree");
    let file = project
        .files()
        .get(locations[0].site.file)
        .expect("file handle");
    assert_eq!(file.relative.as_str(), "common/national_focus/a.txt");
    assert!(!locations[0].site.span.is_empty());
}

#[test]
fn type_counts_are_sorted() {
    let Some(schema) = real_schema() else {
        return;
    };
    let (project, _game, _documents) = fake_project(&[(
        "common/national_focus/a.txt",
        "focus_tree = {\n id = tree\n focus = { id = A }\n focus = { id = B }\n}\n",
    )]);
    let database = build(&project, &schema).expect("index");
    let counts = database.type_counts();
    assert!(counts.windows(2).all(|pair| pair[0].1 >= pair[1].1));
    assert!(
        counts
            .iter()
            .any(|(name, count)| *name == "focus" && *count == 2)
    );
}

#[test]
fn empty_schema_indexes_nothing() {
    let (_project, _game, _documents) = fake_project(&[("common/a.txt", "x = { }\n")]);
    // Rebuild a project because empty_schema needs no config; reuse files through a
    // second load with the same synthetic layout.
    let schema = empty_schema();
    let (project, _game2, _documents2) = fake_project(&[("common/a.txt", "x = { }\n")]);
    let database = build(&project, &schema).expect("index");
    assert_eq!(database.total_definitions(), 0);
    assert_eq!(database.stats.files_parsed, 0);
}

#[test]
fn supports_types_with_a_path() {
    let Some(schema) = real_schema() else {
        return;
    };
    let focus = schema.types.get("focus").expect("focus type");
    assert!(supports_type(focus));
}

#[test]
fn indexes_localisation_languages_structurally() {
    let schema = empty_schema();
    let (project, _game, _documents) = fake_project(&[
        (
            "localisation/english/a_l_english.yml",
            "l_english:\n A_KEY:0 \"A\"\n C_KEY:0 \"C\"\n",
        ),
        (
            "localisation/german/a_l_german.yml",
            "l_german:\n A_KEY:0 \"A\"\n B_KEY:0 \"B\"\n",
        ),
    ]);
    let database = build(&project, &schema).expect("index");
    let english = database.symbols_of("localisation").expect("english keys");
    assert!(english.contains_key("A_KEY"));
    assert!(english.contains_key("C_KEY"));
    assert!(!english.contains_key("B_KEY"));
    let german = database
        .localisation_languages
        .get("german")
        .expect("german keys");
    assert!(german.contains("A_KEY"));
    assert!(german.contains("B_KEY"));
    assert!(
        database
            .localisation_languages
            .get("english")
            .is_some_and(|keys| keys.contains("C_KEY"))
    );
    assert!(database.localisation_files.contains_key("german"));
}

#[test]
fn ignores_utf8_bom_in_localisation_headers() {
    let schema = empty_schema();
    let contents = "\u{feff}l_english:\n BOM_KEY:0 \"text\"\n";
    let (project, _game, _documents) =
        fake_project(&[("localisation/english/bom_l_english.yml", contents)]);
    let database = build(&project, &schema).expect("index");
    let english = database.symbols_of("localisation").expect("english keys");
    // The header is structure, not a key: skipping the BOM must not index it as a symbol.
    assert!(!english.contains_key("\u{feff}l_english"));
    assert!(english.contains_key("BOM_KEY"));
    let location = english
        .get("BOM_KEY")
        .and_then(|locations| locations.first())
        .expect("BOM_KEY location");
    // The BOM is three bytes that stay in the raw file offsets symbol locations report.
    assert_eq!(
        location.site.span.start() as usize,
        contents.find("BOM_KEY").expect("key in contents")
    );
}

#[test]
fn derives_localisation_languages_only_from_directories() {
    let schema = empty_schema();
    let (project, _game, _documents) = fake_project(&[
        (
            "localisation/languages.yml",
            "english:\n display_name: English\n",
        ),
        (
            "localisation/top_l_english.yml",
            "\u{feff}l_english:\n TOP_KEY:0 \"text\"\n",
        ),
    ]);
    let database = build(&project, &schema).expect("index");
    let english = database.symbols_of("localisation").expect("english keys");
    // A top-level file has no language directory, so its language comes from the header line.
    assert!(english.contains_key("TOP_KEY"));
    assert!(!english.contains_key("display_name"));
    // Before the fix the file name became a language and produced a bogus coverage warning.
    assert!(
        !database
            .localisation_languages
            .contains_key("languages.yml")
    );
    assert!(!database.localisation_files.contains_key("languages.yml"));
    assert!(
        database
            .localisation_languages
            .get("english")
            .is_some_and(|keys| keys.contains("TOP_KEY"))
    );
}

#[test]
fn indexes_real_game_when_available() {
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
    eprintln!(
        "real game: {} files, {} definitions, {} duplicates",
        database.stats.files_parsed,
        database.stats.definitions,
        database.duplicates.len()
    );
    assert!(database.count("focus") > 1_000);
    assert!(database.count("focus_tree") > 50);
    assert!(database.count("event") > 1_000);
    assert!(database.count("idea") > 1_000);
    assert!(database.count("state") > 100);
    assert!(database.count("character") > 1_000);
    assert!(database.count("combat_tactic") < 100);
}
