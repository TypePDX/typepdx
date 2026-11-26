//! `type_per_file` extraction: OOB files are named by their file stem.

use std::fs;
use std::path::Path;

use tpd_config::{CwtDatabase, Provenance, Schema, generate};
use tpd_index::build as build_index;
use tpd_project::{MapEnvironment, Project, ProjectRequest, load_project_with_env};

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

#[test]
fn oob_files_are_definitions_named_by_file_stem() {
    let Some(schema) = schema() else {
        return;
    };
    let (project, _game, _documents) = fake_project(&[(
        "history/units/AFA_1936.txt",
        "division_template = {\n\
         \tname = \"Qafar Sefari\"\n\
         \tdivision_names_group = AFA_INF_01\n\
         }\n\
         units = {\n\
         \tdivision = { location = 13240 }\n\
         }\n",
    )]);
    let index = build_index(&project, &schema).expect("index");
    assert!(
        index.contains("oob", "AFA_1936"),
        "OOB definition should be named by the file stem: {:?}",
        index
            .symbols_of("oob")
            .map(|symbols| symbols.keys().take(8).collect::<Vec<_>>())
    );
    assert!(
        !index.contains("oob", "division_template"),
        "structural blocks are not OOB definitions"
    );
}
