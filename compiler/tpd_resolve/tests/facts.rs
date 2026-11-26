//! Call-graph and dataflow facts collected next to resolution.

use std::fs;
use std::path::{Path, PathBuf};

use tpd_config::{CwtDatabase, Provenance, Schema, generate};
use tpd_project::{MapEnvironment, Project, ProjectRequest, load_project_with_env};
use tpd_resolve::{DataflowCode, analyze_dataflow, build_call_graph};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn real_schema() -> Option<Schema> {
    let root = repo_root().join("third_party/cwtools-hoi4-config/Config");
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
fn reports_temporary_variable_read_before_write() {
    let (project, _game, _documents) = fake_project(&[
        (
            "common/scripted_effects/test.txt",
            "good_effect = {\n set_temp_variable = { var = tmp_a value = 1 }\n add_to_variable = { tmp_a = 2 }\n save_event_target_as = target_x\n}\n",
        ),
        (
            "common/scripted_triggers/test.txt",
            "check_effect = { check_variable = { var = temp_missing value = 1 } }\n",
        ),
    ]);
    let report = analyze_dataflow(&project, &empty_schema(), &tpd_index::ContentDb::default())
        .expect("dataflow");
    assert!(report.files >= 2);
    assert!(
        report.issues.iter().any(
            |issue| issue.code == DataflowCode::TempVariableReadBeforeWrite
                && issue.message.contains("temp_missing")
        ),
        "{:?}",
        report.issues
    );
    assert!(
        report
            .variables
            .get("tmp_a")
            .is_some_and(|facts| !facts.writes.is_empty())
    );
    assert!(
        report
            .event_targets
            .get("target_x")
            .is_some_and(|facts| !facts.writes.is_empty())
    );
}

#[test]
fn dataflow_report_serializes() {
    let (project, _game, _documents) = fake_project(&[(
        "common/scripted_effects/test.txt",
        "effect = { set_temp_variable = { var = tmp_a value = 1 } }\n",
    )]);
    let report = analyze_dataflow(&project, &empty_schema(), &tpd_index::ContentDb::default())
        .expect("dataflow");
    assert_eq!(report.write_count(), 1);
    let json = report.to_json_pretty(&project).expect("serialize report");
    assert!(json.contains("tmp_a"));
    assert!(json.contains("\"variables\""));
}

#[test]
fn builds_scripted_call_graph_and_finds_dead_code() {
    let Some(schema) = real_schema() else {
        return;
    };
    let (project, _game, _documents) = fake_project(&[
        (
            "common/scripted_effects/a.txt",
            "root_effect = {\n used_effect = { }\n $DYN_EFFECT$ = { add_political_power = 1 }\n}\nused_effect = { helper_effect = { } }\nhelper_effect = { add_political_power = 1 }\ndead_effect = { add_political_power = 1 }\n",
        ),
        (
            "events/a.txt",
            "add_namespace = test\ncountry_event = { id = test.1 immediate = { root_effect = { } } }\n",
        ),
    ]);
    let index = tpd_index::build(&project, &schema).expect("index");
    let report = build_call_graph(&project, &schema, &index).expect("call graph");
    let reachable: Vec<&str> = report.nodes.iter().map(|node| node.name.as_str()).collect();
    assert!(reachable.contains(&"root_effect"), "{reachable:?}");
    assert!(reachable.contains(&"used_effect"), "{reachable:?}");
    assert!(report.roots > 0);
    assert!(report.dynamic_calls > 0);
    assert!(
        report
            .dead
            .iter()
            .any(|name| name.as_str() == "dead_effect"),
        "{:?}",
        report.dead
    );
    assert!(
        !report
            .dead
            .iter()
            .any(|name| name.as_str() == "helper_effect"),
        "{:?}",
        report.dead
    );
    let json = report
        .to_json_pretty(&project)
        .expect("serialize call graph");
    assert!(json.contains("\"nodes\""));
    assert!(json.contains("\"dead\""));
}

#[test]
fn call_graph_skips_script_constants() {
    let Some(schema) = real_schema() else {
        return;
    };
    let (project, _game, _documents) = fake_project(&[
        (
            "common/scripted_effects/a.txt",
            "@BIG_STATE_SUPPORT_VALUE = 9\n@X_leftmost = 3\nroot_effect = { used_effect = { } }\nused_effect = { add_political_power = 1 }\ndead_effect = { add_political_power = 1 }\n",
        ),
        (
            "events/a.txt",
            "add_namespace = test\ncountry_event = { id = test.1 immediate = { root_effect = { } } }\n",
        ),
    ]);
    let index = tpd_index::build(&project, &schema).expect("index");
    assert!(
        !index
            .symbols_of("scripted_effect")
            .is_some_and(|definitions| {
                definitions
                    .keys()
                    .any(|name| name.as_str().starts_with('@'))
            }),
        "script constants must not be indexed as scripted effect definitions"
    );

    let report = build_call_graph(&project, &schema, &index).expect("call graph");
    let nodes: Vec<&str> = report.nodes.iter().map(|node| node.name.as_str()).collect();
    assert!(
        nodes.iter().all(|name| !name.starts_with('@')),
        "script constants are not callables: {nodes:?}"
    );
    assert!(
        report
            .dead
            .iter()
            .all(|name| !name.as_str().starts_with('@')),
        "{:?}",
        report.dead
    );
    assert!(
        report
            .dead
            .iter()
            .any(|name| name.as_str() == "dead_effect"),
        "genuinely unreachable definitions stay reported: {:?}",
        report.dead
    );
    assert!(
        !report
            .dead
            .iter()
            .any(|name| name.as_str() == "used_effect"),
        "reachable definitions stay out of the dead list: {:?}",
        report.dead
    );
}
