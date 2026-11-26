//! Flag set/check correlation over script forms and spelling.
//!
//! PDX script accepts both the atom form (`set_country_flag = X`) and the block-value form
//! (`set_country_flag = { flag = X value = 1 }`) for the same operation, and flag names
//! compare case-insensitively. `TPD3007`/`TPD3008` must correlate the two forms and the two
//! spellings; only genuinely unpaired flags stay reported, quoting the script spelling.

use std::fs;
use std::path::Path;

use tpd_check::{CheckOptions, CheckReport, Code, check};
use tpd_config::{CwtDatabase, Provenance, Schema, generate};
use tpd_index::build as build_index;
use tpd_project::{MapEnvironment, Project, ProjectRequest, load_project_with_env};
use tpd_resolve::{ResolvedProject, resolve_project};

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

fn fake_module(files: &[(&str, &str)]) -> tempfile::TempDir {
    let module = tempfile::tempdir().expect("mod");
    write(
        &module.path().join("descriptor.mod"),
        "name=\"Flag Test Mod\"\n",
    );
    for (relative, contents) in files {
        write(&module.path().join(relative), contents);
    }
    module
}

fn load(game: &Path, module: &Path) -> (Project, tempfile::TempDir) {
    let documents = tempfile::tempdir().expect("documents");
    let request = ProjectRequest {
        game_dir: Some(game.to_path_buf()),
        mod_paths: vec![module.to_path_buf()],
        load_enabled_mods: false,
        documents_dir: Some(documents.path().to_path_buf()),
    };
    let project = load_project_with_env(&request, &MapEnvironment::new()).expect("project");
    (project, documents)
}

fn run(schema: &Schema, project: &Project) -> (CheckReport, ResolvedProject) {
    let index = build_index(project, schema).expect("index");
    let resolved = resolve_project(project, schema, &index).expect("resolve");
    let report = check(
        project,
        schema,
        &index,
        &resolved,
        &CheckOptions::default(),
        None,
    );
    (report, resolved)
}

fn messages(report: &CheckReport, code: Code) -> Vec<&str> {
    report
        .of_code(code)
        .map(|diagnostic| diagnostic.message.as_str())
        .collect()
}

#[test]
fn correlates_block_value_flag_forms() {
    let Some(schema) = schema() else {
        return;
    };
    let game = fake_game(&[("events/game.txt", "add_namespace = game\n")]);
    let module = fake_module(&[
        (
            "common/scripted_effects/flags.txt",
            "use_flags = {\n set_country_flag = { flag = BLOCK_COUNTRY value = 1 }\n set_global_flag = ATOM_GLOBAL\n set_state_flag = TRULY_UNREAD_FLAG\n}\n",
        ),
        (
            "events/flags.txt",
            "add_namespace = test\ncountry_event = {\n id = test.1\n trigger = {\n  has_country_flag = BLOCK_COUNTRY\n  has_global_flag = { flag = ATOM_GLOBAL value = 1 }\n  has_country_flag = truly_missing_flag\n }\n immediate = { use_flags = yes }\n}\n",
        ),
    ]);
    let (project, _documents) = load(game.path(), module.path());
    let (report, _resolved) = run(&schema, &project);

    let never_set = messages(&report, Code::FlagCheckedNeverSet);
    assert!(
        !never_set
            .iter()
            .any(|message| message.contains("BLOCK_COUNTRY")),
        "a block-form setter must count as a write: {never_set:?}"
    );
    assert!(
        !never_set
            .iter()
            .any(|message| message.contains("ATOM_GLOBAL")),
        "a block-form check must count as a read: {never_set:?}"
    );
    assert!(
        never_set
            .iter()
            .any(|message| message.contains("truly_missing_flag")),
        "an unpaired check must stay reported: {never_set:?}"
    );

    let never_checked = messages(&report, Code::FlagSetNeverChecked);
    assert!(
        !never_checked
            .iter()
            .any(|message| message.contains("ATOM_GLOBAL")),
        "a block-form check must satisfy an atom-form write: {never_checked:?}"
    );
    assert!(
        never_checked
            .iter()
            .any(|message| message.contains("TRULY_UNREAD_FLAG")),
        "an unpaired write must stay reported: {never_checked:?}"
    );
}

#[test]
fn correlates_case_only_flag_spelling_differences() {
    let Some(schema) = schema() else {
        return;
    };
    let game = fake_game(&[("events/game.txt", "add_namespace = game\n")]);
    let module = fake_module(&[
        (
            "common/scripted_effects/flags.txt",
            "case_effect = { set_country_flag = sov_old_focus_tree set_global_flag = Mixed_Case_Unread }\n",
        ),
        (
            "events/flags.txt",
            "add_namespace = test\ncountry_event = {\n id = test.1\n trigger = {\n  has_country_flag = SOV_old_focus_tree\n  has_state_flag = MISSING_Global_Flag\n }\n immediate = { case_effect = yes }\n}\n",
        ),
    ]);
    let (project, _documents) = load(game.path(), module.path());
    let (report, _resolved) = run(&schema, &project);

    let never_set = messages(&report, Code::FlagCheckedNeverSet);
    assert!(
        !never_set
            .iter()
            .any(|message| message.contains("old_focus_tree")),
        "a case-only spelling difference must still correlate: {never_set:?}"
    );
    assert!(
        never_set
            .iter()
            .any(|message| message.contains("MISSING_Global_Flag")),
        "diagnostics must quote the script spelling: {never_set:?}"
    );

    let never_checked = messages(&report, Code::FlagSetNeverChecked);
    assert!(
        !never_checked
            .iter()
            .any(|message| message.contains("sov_old_focus_tree")),
        "a case-only spelling difference must still correlate: {never_checked:?}"
    );
    assert!(
        never_checked
            .iter()
            .any(|message| message.contains("Mixed_Case_Unread")),
        "diagnostics must quote the script spelling: {never_checked:?}"
    );
}
