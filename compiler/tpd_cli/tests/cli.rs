//! CLI behaviour over fixtures and synthetic projects.

use std::fs;
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn cwt_config() -> Option<PathBuf> {
    let config = repo_root().join("third_party/cwtools-hoi4-config/Config");
    config.is_dir().then_some(config)
}

fn run(args: &[&str]) -> (i32, String, String) {
    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = match tpd_cli::run_with(args, &mut out, &mut err) {
        Ok(code) => code,
        Err(error) => {
            err.extend_from_slice(error.to_string().as_bytes());
            2
        }
    };
    (
        code,
        String::from_utf8_lossy(&out).into_owned(),
        String::from_utf8_lossy(&err).into_owned(),
    )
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

#[test]
fn version_prints_name() {
    let (code, out, _err) = run(&["typepdx", "version"]);
    assert_eq!(code, 0);
    assert!(out.starts_with("typepdx "), "{out}");
}

#[test]
fn verifies_round_trip_fixture() {
    let fixture = repo_root().join("tests/fixtures/pdx/basic.txt");
    let (code, out, _err) = run(&["typepdx", "verify", fixture.to_str().unwrap_or_default()]);
    assert_eq!(code, 0);
    assert!(out.contains("OK "), "{out}");
}

#[test]
fn parses_and_formats_fixture() {
    let fixture = repo_root().join("tests/fixtures/pdx/basic.txt");
    let (code, out, _err) = run(&["typepdx", "parse", fixture.to_str().unwrap_or_default()]);
    assert_eq!(code, 0);
    assert!(out.contains("syntax errors"), "{out}");

    let temp = tempfile::tempdir().expect("temp");
    let copy = temp.path().join("basic.txt");
    fs::copy(&fixture, &copy).expect("copy");
    let (code, _out, _err) = run(&[
        "typepdx",
        "format",
        "--write",
        copy.to_str().unwrap_or_default(),
    ]);
    assert_eq!(code, 0);
}

#[test]
fn schema_generates_tables_and_digest() {
    let Some(config) = cwt_config() else {
        return;
    };
    let temp = tempfile::tempdir().expect("temp");
    let out = temp.path().join("schema.json");
    let summary = temp.path().join("summary.json");
    let (code, stdout, stderr) = run(&[
        "typepdx",
        "schema",
        "--config",
        config.to_str().unwrap_or_default(),
        "--out",
        out.to_str().unwrap_or_default(),
        "--summary",
        summary.to_str().unwrap_or_default(),
    ]);
    assert_eq!(code, 0, "{stderr}");
    assert!(stdout.contains("digest: "), "{stdout}");
    assert!(out.is_file());
    let summary_text = fs::read_to_string(&summary).expect("summary");
    assert!(summary_text.contains("\"digest\""));
}

#[test]
fn jump_table_verifies_committed_summary() {
    let Some(config) = cwt_config() else {
        return;
    };
    let committed = repo_root().join("generated/jump_table.summary.json");
    if !committed.is_file() {
        return;
    }
    let temp = tempfile::tempdir().expect("temp");
    let out = temp.path().join("jump_table.json");
    let (code, stdout, stderr) = run(&[
        "typepdx",
        "jump-table",
        "--config",
        config.to_str().unwrap_or_default(),
        "--out",
        out.to_str().unwrap_or_default(),
        "--verify",
        committed.to_str().unwrap_or_default(),
    ]);
    assert_eq!(code, 0, "{stderr}");
    assert!(stdout.contains("digest"), "{stdout}");
    assert!(out.is_file());
}

#[test]
fn checks_synthetic_project() {
    let Some(config) = cwt_config() else {
        return;
    };
    let game = fake_game(&[(
        "events/a.txt",
        "add_namespace = test\ncountry_event = { id = test.1 title = test.1.t }\n",
    )]);
    let temp = tempfile::tempdir().expect("temp");
    let report = temp.path().join("check.json");
    let (code, stdout, stderr) = run(&[
        "typepdx",
        "check",
        "--game",
        game.path().to_str().unwrap_or_default(),
        "--config",
        config.to_str().unwrap_or_default(),
        "--out",
        report.to_str().unwrap_or_default(),
        "--limit",
        "5",
    ]);
    assert!(code == 0 || code == 1, "{stderr}");
    assert!(stdout.contains("diagnostics:"), "{stdout}");
    assert!(report.is_file());
    let report_text = fs::read_to_string(&report).expect("report");
    assert!(report_text.contains("\"diagnostics\""));
}

#[test]
fn builds_tpd_sources() {
    let Some(config) = cwt_config() else {
        return;
    };
    let game = fake_game(&[]);
    let temp = tempfile::tempdir().expect("temp");
    let source = temp.path().join("src");
    write(
        &source.join("focus.tpd"),
        "module test\nfocus_tree tree {\n focus root {\n  icon = GFX_goal\n  x = 0\n  y = 0\n }\n}\n",
    );
    let out = temp.path().join("out");
    let (code, stdout, stderr) = run(&[
        "typepdx",
        "build",
        "--src",
        source.to_str().unwrap_or_default(),
        "--game",
        game.path().to_str().unwrap_or_default(),
        "--config",
        config.to_str().unwrap_or_default(),
        "--out",
        out.to_str().unwrap_or_default(),
    ]);
    assert_eq!(code, 0, "{stderr}");
    assert!(stdout.contains("module test"), "{stdout}");
    let focus = out.join("common/national_focus/test_tpd.txt");
    assert!(focus.is_file());
    let (code, _stdout, stderr) = run(&[
        "typepdx",
        "build",
        "--src",
        source.to_str().unwrap_or_default(),
        "--game",
        game.path().to_str().unwrap_or_default(),
        "--config",
        config.to_str().unwrap_or_default(),
        "--out",
        out.to_str().unwrap_or_default(),
        "--check",
    ]);
    assert_eq!(code, 0, "{stderr}");
}

#[test]
fn reports_reachability_without_schema() {
    let game = fake_game(&[(
        "common/national_focus/tree.txt",
        "focus_tree = {\n id = tree\n focus = { id = A }\n focus = { id = C prerequisite = { focus = MISSING } }\n}\n",
    )]);
    let (code, stdout, stderr) = run(&[
        "typepdx",
        "reachability",
        "--game",
        game.path().to_str().unwrap_or_default(),
    ]);
    assert_eq!(code, 0, "{stderr}");
    assert!(stdout.contains("focus trees: 1"), "{stdout}");
    assert!(stdout.contains("unreachable `C`"), "{stdout}");
}

#[test]
fn builds_cfg_for_scripted_effect() {
    let Some(config) = cwt_config() else {
        return;
    };
    let game = fake_game(&[(
        "common/scripted_effects/a.txt",
        "my_effect = {\n if = { limit = { has_war = yes } add_political_power = 10 }\n add_political_power = 5\n}\n",
    )]);
    let (code, stdout, stderr) = run(&[
        "typepdx",
        "cfg",
        "--effect",
        "my_effect",
        "--game",
        game.path().to_str().unwrap_or_default(),
        "--config",
        config.to_str().unwrap_or_default(),
    ]);
    assert_eq!(code, 0, "{stderr}");
    assert!(stdout.contains("digraph effect_cfg"), "{stdout}");
}

#[test]
fn codegen_writes_rule_file() {
    let game = fake_game(&[]);
    let temp = tempfile::tempdir().expect("temp");
    let spec = temp.path().join("spec.json");
    write(
        &spec,
        r#"{"game_rules":[{"name":"TPD_choice","default":"A","options":[{"name":"A"},{"name":"B"}]}]}"#,
    );
    let out = temp.path().join("generated");
    let (code, stdout, stderr) = run(&[
        "typepdx",
        "codegen",
        "--spec",
        spec.to_str().unwrap_or_default(),
        "--game",
        game.path().to_str().unwrap_or_default(),
        "--out",
        out.to_str().unwrap_or_default(),
    ]);
    assert_eq!(code, 0, "{stderr}");
    assert!(stdout.contains("game_rule"), "{stdout}");
    assert!(
        out.join("common/game_rules/typepdx_generated.txt")
            .is_file()
    );
}

#[test]
fn patch_applies_merge_to_project() {
    let game = fake_game(&[(
        "common/ideas/test.txt",
        "ideas = {\n country = {\n  TEST_IDEA = {\n   picture = GFX_idea\n  }\n }\n}\n",
    )]);
    let temp = tempfile::tempdir().expect("temp");
    let spec = temp.path().join("patch.json");
    write(
        &spec,
        r#"{"patches":[{"target":"common/ideas/*.txt","path":["ideas","country","TEST_IDEA"],"op":"merge","value":"modifier = { stability = 0.1 }"}]}"#,
    );
    let out = temp.path().join("patched");
    let (code, stdout, stderr) = run(&[
        "typepdx",
        "patch",
        "--spec",
        spec.to_str().unwrap_or_default(),
        "--game",
        game.path().to_str().unwrap_or_default(),
        "--out",
        out.to_str().unwrap_or_default(),
    ]);
    assert_eq!(code, 0, "{stderr}");
    assert!(stdout.contains("wrote"), "{stdout}");
    let written = fs::read_to_string(out.join("common/ideas/test.txt")).expect("patched file");
    assert!(written.contains("stability = 0.1"));
}

#[test]
fn unknown_command_is_a_usage_error() {
    let (code, _out, err) = run(&["typepdx", "nonsense"]);
    assert_eq!(code, 2);
    assert!(!err.is_empty());
}

#[test]
fn repeated_check_output_is_stable() {
    let Some(config) = cwt_config() else {
        return;
    };
    let game = fake_game(&[(
        "events/a.txt",
        "add_namespace = test\ncountry_event = { id = test.1 title = test.1.t }\n",
    )]);
    let args = [
        "typepdx",
        "check",
        "--game",
        game.path().to_str().unwrap_or_default(),
        "--config",
        config.to_str().unwrap_or_default(),
        "--limit",
        "5",
    ];
    let (first_code, first_out, _first_err) = run(&args);
    let (second_code, second_out, _second_err) = run(&args);
    assert_eq!(first_code, second_code);
    assert_eq!(first_out, second_out);
    let mut no_cache = args.to_vec();
    no_cache.push("--no-cache");
    let (third_code, third_out, _third_err) = run(&no_cache);
    assert_eq!(first_code, third_code);
    assert_eq!(first_out, third_out);
}

#[test]
fn build_cache_replays_unchanged_sources() {
    let Some(config) = cwt_config() else {
        return;
    };
    let game = fake_game(&[]);
    let temp = tempfile::tempdir().expect("temp");
    let source = temp.path().join("src");
    write(
        &source.join("focus.tpd"),
        "module test\nfocus_tree tree {\n focus root {\n  icon = GFX_goal\n  x = 0\n  y = 0\n }\n}\n",
    );
    let out = temp.path().join("out");
    let args = [
        "typepdx",
        "build",
        "--src",
        source.to_str().unwrap_or_default(),
        "--game",
        game.path().to_str().unwrap_or_default(),
        "--config",
        config.to_str().unwrap_or_default(),
        "--out",
        out.to_str().unwrap_or_default(),
    ];
    let (first_code, first_out, _first_err) = run(&args);
    let (second_code, second_out, _second_err) = run(&args);
    assert_eq!(first_code, 0);
    assert_eq!(first_code, second_code);
    assert_eq!(first_out, second_out);
    // Editing the source invalidates only that source's entry.
    write(
        &source.join("focus.tpd"),
        "module test\nfocus_tree tree {\n focus root {\n  icon = GFX_other\n  x = 0\n  y = 0\n }\n}\n",
    );
    let (third_code, third_out, _third_err) = run(&args);
    assert_eq!(third_code, 0);
    assert_eq!(first_out, third_out);
    let focus = fs::read_to_string(out.join("common/national_focus/test_tpd.txt")).expect("focus");
    assert!(focus.contains("GFX_other"), "{focus}");
}

#[test]
fn check_dataflow_analysis_is_opt_in() {
    let Some(config) = cwt_config() else {
        return;
    };
    let game = fake_game(&[(
        "common/scripted_effects/a.txt",
        "test_effect = {\n check_variable = { var = temp_missing value = 1 }\n}\n",
    )]);
    let base = [
        "typepdx",
        "check",
        "--game",
        game.path().to_str().unwrap_or_default(),
        "--config",
        config.to_str().unwrap_or_default(),
        "--limit",
        "0",
    ];
    let (code, stdout, _stderr) = run(&base);
    assert!(!stdout.contains("TPD4001"), "{stdout}");
    assert!(code == 0 || code == 1);
    let mut args = base.to_vec();
    args.push("--analysis");
    args.push("dataflow");
    let (_code, stdout, _stderr) = run(&args);
    assert!(stdout.contains("TPD4001"), "{stdout}");
    assert!(stdout.contains("temp_missing"), "{stdout}");
}

#[test]
fn baseline_reports_only_new_diagnostics() {
    let Some(config) = cwt_config() else {
        return;
    };
    let game = fake_game(&[(
        "events/a.txt",
        "add_namespace = test\ncountry_event = { id = test.1 immediate = { definitely_not_an_effect = yes } }\n",
    )]);
    let temp = tempfile::tempdir().expect("temp");
    let baseline = temp.path().join("baseline.json");
    let filtered = temp.path().join("filtered.json");
    let base = |out: &std::path::Path| {
        vec![
            "typepdx".to_owned(),
            "check".to_owned(),
            "--game".to_owned(),
            game.path().to_str().unwrap_or_default().to_owned(),
            "--config".to_owned(),
            config.to_str().unwrap_or_default().to_owned(),
            "--out".to_owned(),
            out.to_str().unwrap_or_default().to_owned(),
            "--limit".to_owned(),
            "0".to_owned(),
            "--strict".to_owned(),
        ]
    };
    let first_args = base(&baseline);
    let first_args: Vec<&str> = first_args.iter().map(String::as_str).collect();
    let (first_code, _stdout, _stderr) = run(&first_args);
    assert_eq!(first_code, 1);

    let mut second_args = base(&filtered);
    second_args.push("--baseline".to_owned());
    second_args.push(baseline.to_str().unwrap_or_default().to_owned());
    let second_args: Vec<&str> = second_args.iter().map(String::as_str).collect();
    let (second_code, second_stdout, _stderr) = run(&second_args);
    assert_eq!(second_code, 0, "{second_stdout}");
    assert!(
        !second_stdout.contains("definitely_not_an_effect"),
        "{second_stdout}"
    );

    write(
        &game.path().join("events/b.txt"),
        "add_namespace = test\ncountry_event = { id = test.2 immediate = { another_unknown_effect = yes } }\n",
    );
    let mut third_args = base(&filtered);
    third_args.push("--baseline".to_owned());
    third_args.push(baseline.to_str().unwrap_or_default().to_owned());
    let third_args: Vec<&str> = third_args.iter().map(String::as_str).collect();
    let (third_code, third_stdout, _stderr) = run(&third_args);
    assert_eq!(third_code, 1, "{third_stdout}");
    assert!(
        third_stdout.contains("another_unknown_effect"),
        "{third_stdout}"
    );
    assert!(
        !third_stdout.contains("definitely_not_an_effect"),
        "{third_stdout}"
    );
}

#[test]
fn scope_filters_mod_diagnostics() {
    let Some(config) = cwt_config() else {
        return;
    };
    let game = fake_game(&[]);
    let module = tempfile::tempdir().expect("mod");
    write(&module.path().join("descriptor.mod"), "name=\"Test Mod\"\n");
    write(
        &module.path().join("events/a.txt"),
        "add_namespace = test\ncountry_event = { id = test.1 immediate = { mod_only_unknown_effect = yes } }\n",
    );
    let base = [
        "typepdx",
        "check",
        "--game",
        game.path().to_str().unwrap_or_default(),
        "--mod",
        module.path().to_str().unwrap_or_default(),
        "--config",
        config.to_str().unwrap_or_default(),
        "--limit",
        "0",
    ];
    let (_, vanilla_stdout, _) = run(&base);
    assert!(vanilla_stdout.contains("mod_only_unknown_effect"));
    let mut vanilla_args = base.to_vec();
    vanilla_args.push("--scope");
    vanilla_args.push("vanilla");
    let (_, vanilla_stdout, _) = run(&vanilla_args);
    assert!(
        !vanilla_stdout.contains("mod_only_unknown_effect"),
        "{vanilla_stdout}"
    );
    let mut mod_args = base.to_vec();
    mod_args.push("--scope");
    mod_args.push("mods");
    let (_, mod_stdout, _) = run(&mod_args);
    assert!(
        mod_stdout.contains("mod_only_unknown_effect"),
        "{mod_stdout}"
    );
}

#[test]
fn explains_schema_names() {
    let Some(config) = cwt_config() else {
        return;
    };
    let (code, stdout, stderr) = run(&[
        "typepdx",
        "explain",
        "add_political_power",
        "--config",
        config.to_str().unwrap_or_default(),
    ]);
    assert_eq!(code, 0, "{stderr}");
    assert!(stdout.contains("effect `add_political_power`"), "{stdout}");
    assert!(stdout.contains("shape:"), "{stdout}");
    assert!(stdout.contains("scopes:"), "{stdout}");
    let (code, _stdout, _stderr) = run(&[
        "typepdx",
        "explain",
        "not_a_schema_name",
        "--config",
        config.to_str().unwrap_or_default(),
    ]);
    assert_eq!(code, 1);
}

#[test]
fn cache_status_and_clean() {
    let root = tempfile::tempdir().expect("cache");
    write(&root.path().join("schema-aa.json"), "{}");
    write(&root.path().join("index-bb.json"), "{}");
    write(&root.path().join("notes.txt"), "ignored");
    let (code, stdout, stderr) = run(&[
        "typepdx",
        "cache",
        "--dir",
        root.path().to_str().unwrap_or_default(),
        "status",
    ]);
    assert_eq!(code, 0, "{stderr}");
    assert!(stdout.contains("schema: 1 entries"), "{stdout}");
    assert!(stdout.contains("index: 1 entries"), "{stdout}");
    assert!(stdout.contains("total: 2 entries"), "{stdout}");

    let (code, stdout, stderr) = run(&[
        "typepdx",
        "cache",
        "--dir",
        root.path().to_str().unwrap_or_default(),
        "clean",
    ]);
    assert_eq!(code, 0, "{stderr}");
    assert!(stdout.contains("removed 2 cache entries"), "{stdout}");
    assert!(!root.path().join("schema-aa.json").exists());
    assert!(root.path().join("notes.txt").exists());
    let (_, stdout, _) = run(&[
        "typepdx",
        "cache",
        "--dir",
        root.path().to_str().unwrap_or_default(),
        "status",
    ]);
    assert!(stdout.contains("(empty)"), "{stdout}");
}

#[test]
fn check_writes_sarif_report() {
    let Some(config) = cwt_config() else {
        return;
    };
    let game = fake_game(&[(
        "events/a.txt",
        "add_namespace = test\ncountry_event = { id = test.1 immediate = { definitely_not_an_effect = yes } }\n",
    )]);
    let temp = tempfile::tempdir().expect("temp");
    let sarif = temp.path().join("report.sarif");
    let (code, stdout, stderr) = run(&[
        "typepdx",
        "check",
        "--game",
        game.path().to_str().unwrap_or_default(),
        "--config",
        config.to_str().unwrap_or_default(),
        "--sarif",
        sarif.to_str().unwrap_or_default(),
    ]);
    assert!(code == 0 || code == 1, "{stderr}");
    let text = fs::read_to_string(&sarif).expect("sarif");
    let value: serde_json::Value = serde_json::from_str(&text).expect("sarif json");
    assert_eq!(value["version"], "2.1.0");
    assert!(
        value["runs"][0]["results"]
            .as_array()
            .is_some_and(|results| !results.is_empty()),
        "{text}"
    );
    assert!(stdout.contains("diagnostics:"), "{stdout}");
}

#[test]
fn callgraph_reports_dead_scripted_definitions() {
    let Some(config) = cwt_config() else {
        return;
    };
    let game = fake_game(&[
        (
            "common/scripted_effects/a.txt",
            "root_effect = { used_effect = { } }\nused_effect = { add_political_power = 1 }\ndead_effect = { add_political_power = 1 }\n",
        ),
        (
            "events/a.txt",
            "add_namespace = test\ncountry_event = { id = test.1 immediate = { root_effect = { } } }\n",
        ),
    ]);
    let temp = tempfile::tempdir().expect("temp");
    let report = temp.path().join("callgraph.json");
    let (code, stdout, stderr) = run(&[
        "typepdx",
        "callgraph",
        "--game",
        game.path().to_str().unwrap_or_default(),
        "--config",
        config.to_str().unwrap_or_default(),
        "--out",
        report.to_str().unwrap_or_default(),
    ]);
    assert_eq!(code, 0, "{stderr}");
    assert!(stdout.contains("dead `dead_effect`"), "{stdout}");
    let value: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&report).expect("report")).expect("json");
    assert!(value["dead"].is_array(), "{value}");
}

#[test]
fn fix_previews_case_loc_and_suppression() {
    let Some(config) = cwt_config() else {
        return;
    };
    let game = fake_game(&[
        (
            "localisation/english/a_l_english.yml",
            "l_english:\n EXISTING_KEY:0 \"text\"\n",
        ),
        (
            "events/a.txt",
            "add_namespace = test\ncountry_event = { id = test.1 title = existing_key desc = never_defined_key immediate = { unknown_effect_here = yes } }\n",
        ),
    ]);
    let temp = tempfile::tempdir().expect("temp");
    let report = temp.path().join("fixes.json");
    let (code, stdout, stderr) = run(&[
        "typepdx",
        "fix",
        "--game",
        game.path().to_str().unwrap_or_default(),
        "--config",
        config.to_str().unwrap_or_default(),
        "--json-out",
        report.to_str().unwrap_or_default(),
    ]);
    assert_eq!(code, 0, "{stderr}");
    let value: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&report).expect("report")).expect("json");
    let fixes = value["fixes"].as_array().expect("fix array");
    assert!(
        fixes.iter().any(|fix| fix["kind"] == "case"
            && fix["replacement"] == "EXISTING_KEY"
            && fix["description"]
                .as_str()
                .is_some_and(|text| text.contains("TPD2003"))),
        "{stdout}"
    );
    assert!(
        value["loc_keys"]
            .as_array()
            .is_some_and(|keys| keys.iter().any(|key| key == "never_defined_key")),
        "{stdout}"
    );
    assert!(
        fixes.iter().any(|fix| fix["kind"] == "suppress"),
        "{stdout}"
    );
    assert_eq!(value["apply"], false);
}

#[test]
fn rename_previews_and_writes_overlay() {
    let Some(config) = cwt_config() else {
        return;
    };
    let game = fake_game(&[(
        "common/national_focus/a.txt",
        "focus_tree = {\n id = tree\n focus = { id = OLD_FOCUS }\n focus = { id = OTHER available = { has_completed_focus = OLD_FOCUS } }\n}\n",
    )]);
    let temp = tempfile::tempdir().expect("temp");
    let out = temp.path().join("renamed");
    let (code, stdout, stderr) = run(&[
        "typepdx",
        "rename",
        "focus",
        "OLD_FOCUS",
        "NEW_FOCUS",
        "--game",
        game.path().to_str().unwrap_or_default(),
        "--config",
        config.to_str().unwrap_or_default(),
        "--write",
        "--out",
        out.to_str().unwrap_or_default(),
    ]);
    assert_eq!(code, 0, "{stderr}");
    assert!(stdout.contains("definition"), "{stdout}");
    assert!(stdout.contains("reference"), "{stdout}");
    let text = fs::read_to_string(out.join("common/national_focus/a.txt")).expect("renamed");
    assert!(text.contains("id = NEW_FOCUS"), "{text}");
    assert!(text.contains("has_completed_focus = NEW_FOCUS"), "{text}");
    assert!(!text.contains("OLD_FOCUS"), "{text}");
}

#[test]
fn cfg_exports_conditions_weights_and_unreachable_count() {
    let Some(config) = cwt_config() else {
        return;
    };
    let game = fake_game(&[(
        "common/scripted_effects/a.txt",
        "test_effect = {\n if = { limit = { has_war = yes } add_political_power = 1 }\n random_list = { 50 = { add_political_power = 1 } 50 = { add_political_power = 2 } }\n}\n",
    )]);
    let temp = tempfile::tempdir().expect("temp");
    let out = temp.path().join("cfg.json");
    let (code, stdout, stderr) = run(&[
        "typepdx",
        "cfg",
        "--effect",
        "test_effect",
        "--game",
        game.path().to_str().unwrap_or_default(),
        "--config",
        config.to_str().unwrap_or_default(),
        "--format",
        "json",
        "--out",
        out.to_str().unwrap_or_default(),
    ]);
    assert_eq!(code, 0, "{stderr}");
    assert!(stdout.contains("unreachable"), "{stdout}");
    let value: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&out).expect("cfg")).expect("json");
    let blocks = value["blocks"].as_array().expect("blocks");
    assert!(
        blocks.iter().any(|block| block["condition"].is_string()),
        "{value}"
    );
    assert!(
        blocks.iter().any(|block| block["weight"].is_string()),
        "{value}"
    );
}
