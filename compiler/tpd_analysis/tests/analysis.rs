//! Analyses: jump table, CFG and focus reachability.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use tpd_analysis::{
    BasicBlock, BlockKind, Edge, EdgeKind, Graph, JumpKind, JumpTable, build_cfg,
    focus_reachability,
};
use tpd_config::{CwtDatabase, Provenance, Schema, generate};
use tpd_hir::{Context as HirContext, HirFile, HirId, Lowerer};
use tpd_project::{MapEnvironment, Project, ProjectRequest, load_project_with_env};
use tpd_syntax::{AstNode, SourceFile, parse_pdx};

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
fn jump_table_is_dense_deterministic_and_matches_committed_summary() {
    let Some(schema) = real_schema() else {
        return;
    };
    let table = JumpTable::from_schema(&schema, None);
    assert!(!table.entries.is_empty());
    for (index, entry) in table.entries.iter().enumerate() {
        assert_eq!(entry.id, u32::try_from(index).unwrap_or(u32::MAX));
    }
    assert!(
        table
            .lookup("add_political_power")
            .iter()
            .any(|entry| entry.kind == JumpKind::Effect)
    );
    let summary = table.summary().expect("summary");
    assert_eq!(summary.total, table.entries.len());
    assert_eq!(summary.effects, schema.effects.len());
    assert_eq!(summary.triggers, schema.triggers.len());
    assert_eq!(summary.hash.len(), 64);
    assert_eq!(table.summary().expect("second summary"), summary);

    let committed = repo_root().join("generated/jump_table.summary.json");
    if !committed.is_file() {
        return;
    }
    let text = fs::read_to_string(&committed).expect("read committed summary");
    let expected: serde_json::Value = serde_json::from_str(&text).expect("parse summary");
    assert_eq!(
        expected["hash"].as_str(),
        Some(summary.hash.as_str()),
        "jump table digest diverged from the committed summary"
    );
    assert_eq!(expected["total"].as_u64(), Some(summary.total as u64));
}

fn lower_effect(body: &str) -> (HirFile, HirId, String) {
    let schema = empty_schema();
    let empty = HashSet::new();
    let lowerer = Lowerer::new(&schema, &empty, &empty);
    let text = format!("test_effect = {body}");
    let parse = parse_pdx(text.as_bytes());
    let source = SourceFile::cast(parse.syntax()).expect("source");
    let hir = lowerer.lower_source(&source, HirContext::Effect, &HashSet::new());
    let block = hir
        .statement("test_effect")
        .and_then(|statement| statement.block_id())
        .expect("effect block");
    (hir, block, text)
}

#[test]
fn builds_branching_cfg() {
    let (hir, block, text) = lower_effect(
        "{ if = { limit = { has_war = yes } add_political_power = 5 } else = { add_political_power = -5 } }",
    );
    let graph: Graph = build_cfg(&hir, block, &text);
    assert!(graph.block_count() > 4);
    assert!(graph.edge_count() > 3);
    assert!(
        graph
            .blocks
            .iter()
            .any(|block| block.kind == BlockKind::Branch)
    );
    assert!(
        graph
            .blocks
            .iter()
            .any(|block| block.kind == BlockKind::Merge)
    );
    let condition = graph
        .blocks
        .iter()
        .find_map(|block| block.condition.as_deref())
        .unwrap_or_default();
    assert!(condition.contains("has_war"), "{condition}");
    assert!(graph.unreachable_blocks().is_empty());
    assert!(graph.to_dot().contains("if:"));
    let json = graph.to_json_pretty().expect("serialize graph");
    assert!(json.contains("\"blocks\""));
    assert!(json.contains("add_political_power"));
    assert!(json.contains("\"condition\""));
}

#[test]
fn builds_random_and_iterator_cfg() {
    let (hir, block, text) = lower_effect(
        "{ random_list = { 50 = { add_political_power = 1 } 50 = { add_political_power = 2 } } every_owned_state = { add_state_flag = test } }",
    );
    let graph = build_cfg(&hir, block, &text);
    assert!(
        graph
            .blocks
            .iter()
            .any(|block| block.kind == BlockKind::Random)
    );
    assert!(
        graph
            .blocks
            .iter()
            .any(|block| block.kind == BlockKind::Iterator)
    );
    let weights: Vec<&str> = graph
        .blocks
        .iter()
        .filter_map(|block| block.weight.as_deref())
        .collect();
    assert!(!weights.is_empty(), "random cases should record weights");
    assert!(weights.iter().all(|weight| *weight == "50"), "{weights:?}");
}

#[test]
fn reports_unreachable_blocks() {
    let graph = Graph {
        entry: 0,
        exit: 1,
        blocks: vec![
            BasicBlock {
                id: 0,
                kind: BlockKind::Entry,
                label: "entry".to_owned(),
                statements: Vec::new(),
                condition: None,
                weight: None,
                start: 0,
                end: 0,
            },
            BasicBlock {
                id: 1,
                kind: BlockKind::Exit,
                label: "exit".to_owned(),
                statements: Vec::new(),
                condition: None,
                weight: None,
                start: 0,
                end: 0,
            },
            BasicBlock {
                id: 2,
                kind: BlockKind::Call,
                label: "dead".to_owned(),
                statements: Vec::new(),
                condition: None,
                weight: None,
                start: 0,
                end: 0,
            },
        ],
        edges: vec![Edge {
            from: 0,
            to: 1,
            kind: EdgeKind::Next,
        }],
    };
    assert_eq!(graph.unreachable_blocks(), vec![2]);
}

#[test]
fn reports_unreachable_focus() {
    let (project, _game, _documents) = fake_project(&[(
        "common/national_focus/tree.txt",
        "focus_tree = {\n id = tree\n focus = { id = A }\n focus = { id = B prerequisite = { focus = A } }\n focus = { id = C prerequisite = { focus = MISSING } }\n}\n",
    )]);
    let reachability = focus_reachability(&project).expect("reachability");
    assert_eq!(reachability.trees, 1);
    assert_eq!(reachability.focus_count, 3);
    assert_eq!(reachability.roots, 1);
    assert_eq!(reachability.reachable, 2);
    assert_eq!(reachability.unreachable.len(), 1);
    assert_eq!(reachability.unreachable[0].id.as_str(), "C");
    let json = reachability
        .to_json_pretty(&project)
        .expect("serialize reachability");
    assert!(json.contains("\"unreachable\""));
}

/// Shared focuses included by a tree seed reachability: a prerequisite that names an included
/// shared focus, or a definition connected to it through prerequisite/relative-position links,
/// is not dead content. Definitions that no tree includes stay unreachable, and cycles still
/// are.
#[test]
fn shared_focus_inclusions_anchor_reachability() {
    let (project, _game, _documents) = fake_project(&[
        (
            "common/national_focus/shared_branch.txt",
            "shared_focus = { id = SHARED_ROOT }\nshared_focus = { id = SHARED_CHILD prerequisite = { focus = SHARED_ROOT } relative_position_id = SHARED_ROOT }\nshared_focus = { id = SHARED_DEEP prerequisite = { focus = SHARED_CHILD } relative_position_id = SHARED_CHILD }\nshared_focus = { id = SHARED_UNUSED }\n",
        ),
        (
            "common/national_focus/included_tree.txt",
            "focus_tree = {\n id = included_tree\n shared_focus = SHARED_ROOT\n focus = { id = VIA_DEEP prerequisite = { focus = SHARED_DEEP } }\n focus = { id = VIA_ROOT prerequisite = { focus = SHARED_ROOT } }\n focus = { id = CYCLE_A prerequisite = { focus = CYCLE_B } }\n focus = { id = CYCLE_B prerequisite = { focus = CYCLE_A } }\n focus = { id = MISSING_PREREQ prerequisite = { focus = NOT_DEFINED } }\n}\n",
        ),
        (
            "common/national_focus/mid_tree.txt",
            "focus_tree = {\n id = mid_tree\n shared_focus = SHARED_CHILD\n focus = { id = VIA_MID_CHILD prerequisite = { focus = SHARED_DEEP } }\n}\n",
        ),
        (
            "common/national_focus/plain_tree.txt",
            "focus_tree = {\n id = plain_tree\n focus = { id = UNUSED_SHARED prerequisite = { focus = SHARED_UNUSED } }\n}\n",
        ),
    ]);
    let reachability = focus_reachability(&project).expect("reachability");
    assert_eq!(reachability.trees, 3);
    assert_eq!(reachability.focus_count, 7);
    assert_eq!(reachability.roots, 0);
    assert_eq!(reachability.reachable, 3);
    let unreachable: HashSet<&str> = reachability
        .unreachable
        .iter()
        .map(|focus| focus.id.as_str())
        .collect();
    assert_eq!(unreachable.len(), 4, "{unreachable:?}");
    for id in ["CYCLE_A", "CYCLE_B", "MISSING_PREREQ", "UNUSED_SHARED"] {
        assert!(
            unreachable.contains(id),
            "{id} missing from {unreachable:?}"
        );
    }
}
