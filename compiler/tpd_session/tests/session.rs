//! Session stage ownership and parse-count behaviour.

use std::cell::Cell;
use std::fs;
use std::path::Path;

use tpd_config::{Provenance, Schema};
use tpd_project::{FileReader, MapEnvironment, Project, ProjectRequest, load_project_with_env};
use tpd_session::{Session, SessionOptions};

struct CountingReader {
    reads: Cell<usize>,
    bytes: Cell<usize>,
}

impl CountingReader {
    fn new() -> Self {
        Self {
            reads: Cell::new(0),
            bytes: Cell::new(0),
        }
    }

    fn reads(&self) -> usize {
        self.reads.get()
    }

    fn bytes(&self) -> usize {
        self.bytes.get()
    }
}

impl FileReader for CountingReader {
    fn read(&self, path: &Path) -> std::io::Result<Vec<u8>> {
        let bytes = std::fs::read(path)?;
        self.reads.set(self.reads.get().saturating_add(1));
        self.bytes.set(self.bytes.get().saturating_add(bytes.len()));
        Ok(bytes)
    }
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

fn empty_schema() -> Schema {
    Schema::new(Provenance {
        repo: String::new(),
        commit: String::new(),
        pinned_at: String::new(),
    })
}

fn fixture_files() -> Vec<(&'static str, &'static str)> {
    vec![
        (
            "common/scripted_effects/a.txt",
            "effect_a = { add_political_power = 1 }\n",
        ),
        (
            "events/b.txt",
            "add_namespace = test\ncountry_event = { id = test.1 immediate = { effect_a = yes } }\n",
        ),
        (
            "common/game_rules/rules.txt",
            "test_rule = {\n default = test_rule_a\n test_rule_a = { name = test_rule_a }\n}\n",
        ),
        (
            "localisation/english/l_english.yml",
            "l_english:\n TEST_KEY:0 \"Test\"\n",
        ),
        (
            "interface/a.gfx",
            "spriteTypes = { spriteType = { name = GFX_test } }\n",
        ),
    ]
}

#[test]
fn full_run_parses_each_file_once_per_stage() {
    let (project, _game, _documents) = fake_project(&fixture_files());
    let reader = CountingReader::new();
    let session = Session::open(project, empty_schema(), SessionOptions::default());
    let indexed = session.index(&reader).expect("index");
    assert_eq!(indexed.index_work().parses, 2, "localisation + gfx");
    assert_eq!(reader.reads(), 2);

    let resolved = indexed.resolve_with(&reader).expect("resolve");
    let stats = resolved.stats();
    assert_eq!(stats.resolve.script_files, 3);
    assert_eq!(stats.resolve.parses, 3);
    assert_eq!(stats.resolve.lowers, 3);
    assert_eq!(stats.callgraph_files, 3);
    assert_eq!(stats.dataflow_files, 0);
    assert_eq!(reader.reads(), 5, "call graph/dataflow reuse stage parses");
    assert!(stats.resolve.bytes > 0);
}

#[test]
fn cached_index_skips_the_index_stage_reads() {
    let (project, _game, _documents) = fake_project(&fixture_files());
    let reader = CountingReader::new();
    let session = Session::open(project, empty_schema(), SessionOptions::default());
    let indexed = session.index(&reader).expect("index");
    assert_eq!(reader.reads(), 2);

    // The cache path hands the index back without reading or parsing anything.
    let (project, _game, _documents) = fake_project(&fixture_files());
    let session = Session::open(project, empty_schema(), SessionOptions::default());
    let cached = session.index_with(indexed.index().clone(), Default::default());
    let resolved = cached.resolve_with(&reader).expect("resolve");
    assert_eq!(reader.reads(), 5, "only the resolve stage reads");
    assert_eq!(resolved.stats().index.parses, 0);
    assert_eq!(resolved.stats().resolve.parses, 3);
}

#[test]
fn include_filter_narrows_resolution_lowering() {
    let (project, _game, _documents) = fake_project(&fixture_files());
    let reader = CountingReader::new();
    let options = SessionOptions {
        include: Some(std::collections::HashSet::from([tpd_span::Name::new(
            "events/b.txt",
        )])),
        dataflow: false,
    };
    let session = Session::open(project, empty_schema(), options);
    let indexed = session.index(&reader).expect("index");
    let resolved = indexed.resolve_with(&reader).expect("resolve");
    assert_eq!(resolved.stats().resolve.lowers, 1);
    assert_eq!(resolved.stats().resolve.script_files, 3);
}

#[test]
fn dataflow_facts_are_opt_in() {
    let (project, _game, _documents) = fake_project(&fixture_files());
    let reader = CountingReader::new();
    let options = SessionOptions {
        include: None,
        dataflow: true,
    };
    let session = Session::open(project, empty_schema(), options);
    let resolved = session
        .index(&reader)
        .expect("index")
        .resolve_with(&reader)
        .expect("resolve");
    assert!(resolved.dataflow().is_some());
    assert_eq!(resolved.stats().dataflow_files, 3);
    assert_eq!(reader.reads(), 5, "dataflow reuses resolution parses");
}

#[test]
fn reader_bytes_are_counted() {
    let (project, _game, _documents) = fake_project(&fixture_files());
    let reader = CountingReader::new();
    let session = Session::open(project, empty_schema(), SessionOptions::default());
    let resolved = session
        .index(&reader)
        .expect("index")
        .resolve_with(&reader)
        .expect("resolve");
    assert!(reader.bytes() > 0);
    assert!(resolved.stats().resolve.bytes > 0);
}

#[test]
fn unknown_file_handle_is_a_typed_error() {
    let (project, _game, _documents) = fake_project(&fixture_files());
    let reader = CountingReader::new();
    let indexed = Session::open(project, empty_schema(), SessionOptions::default())
        .index(&reader)
        .expect("index");
    let missing = tpd_span::FileId::new(u32::MAX);
    let error = indexed
        .parse_file(missing, &reader)
        .expect_err("missing file");
    assert!(matches!(error, tpd_session::SessionError::UnknownFile(_)));
}

#[test]
fn project_paths_are_forward_slashed() {
    let (project, _game, _documents) = fake_project(&fixture_files());
    assert!(
        project
            .files()
            .files()
            .iter()
            .all(|file| !file.relative.as_str().contains('\\'))
    );
}
