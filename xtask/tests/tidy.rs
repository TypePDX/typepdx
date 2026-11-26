//! Synthetic-workspace tests for the enforced `cargo xtask tidy` fitness checks.
//!
//! The real workspace cannot be mutated to provoke a violation, so the rules are exercised
//! against tempdir roots shaped like the repository.

use std::fs;
use std::path::{Path, PathBuf};

use tempfile::TempDir;
use xtask::tasks::tidy::{
    DEPENDENCY_ALLOW_LIST, SRC_LINE_BUDGET, TEST_LINE_BUDGET, dependency_violations,
    source_size_violations, tidy_root,
};

fn write(path: &Path, contents: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create fixture directory");
    }
    fs::write(path, contents).expect("write fixture file");
}

fn manifest(name: &str, dependencies: &[&str]) -> String {
    let mut text = format!("[package]\nname = \"{name}\"\n\n[dependencies]\n");
    for dependency in dependencies {
        text.push_str(&format!("{dependency} = {{ workspace = true }}\n"));
    }
    text
}

fn crate_dir(root: &Path, name: &str) -> PathBuf {
    root.join("compiler").join(name)
}

/// Builds a synthetic compiler tree that matches the encoded allow-list exactly.
fn synthetic_workspace() -> TempDir {
    let temp = tempfile::tempdir().expect("create fixture workspace");
    let root = temp.path();
    write(&root.join("AGENTS.md"), "# Rules\n");
    for &(name, dependencies) in DEPENDENCY_ALLOW_LIST {
        let directory = crate_dir(root, name);
        write(&directory.join("Cargo.toml"), &manifest(name, dependencies));
        write(&directory.join("src").join("lib.rs"), "//! fixture crate\n");
        write(
            &directory.join("tests").join("smoke.rs"),
            "//! fixture test\n",
        );
    }
    temp
}

fn padded_lines(count: usize) -> String {
    "// padding\n".repeat(count)
}

#[test]
fn clean_synthetic_workspace_passes() {
    let temp = synthetic_workspace();
    let root = temp.path();
    assert!(tidy_root(root).expect("tidy root").is_empty());
    assert!(
        source_size_violations(root)
            .expect("source sizes")
            .is_empty()
    );
    assert!(
        dependency_violations(root)
            .expect("dependencies")
            .is_empty()
    );
}

#[test]
fn oversized_source_file_is_reported() {
    let temp = synthetic_workspace();
    let root = temp.path();
    let lines = SRC_LINE_BUDGET + 1;
    write(
        &crate_dir(root, "tpd_span").join("src").join("oversized.rs"),
        &padded_lines(lines),
    );
    let violations = tidy_root(root).expect("tidy root");
    assert_eq!(violations.len(), 1, "unexpected violations: {violations:?}");
    assert!(
        violations[0].contains("compiler/tpd_span/src/oversized.rs"),
        "{}",
        violations[0]
    );
    assert!(
        violations[0].contains(&format!("{lines} lines")),
        "{}",
        violations[0]
    );
}

#[test]
fn oversized_test_file_is_reported() {
    let temp = synthetic_workspace();
    let root = temp.path();
    let lines = TEST_LINE_BUDGET + 1;
    write(
        &crate_dir(root, "tpd_check")
            .join("tests")
            .join("oversized.rs"),
        &padded_lines(lines),
    );
    let violations = tidy_root(root).expect("tidy root");
    assert_eq!(violations.len(), 1, "unexpected violations: {violations:?}");
    assert!(
        violations[0].contains("compiler/tpd_check/tests/oversized.rs"),
        "{}",
        violations[0]
    );
    assert!(
        violations[0].contains(&format!("{lines} lines")),
        "{}",
        violations[0]
    );
}

#[test]
fn undeclared_dependency_edge_is_rejected() {
    let temp = synthetic_workspace();
    let root = temp.path();
    write(
        &crate_dir(root, "tpd_span").join("Cargo.toml"),
        &manifest("tpd_span", &["tpd_missing"]),
    );
    let violations = tidy_root(root).expect("tidy root");
    assert_eq!(violations.len(), 1, "unexpected violations: {violations:?}");
    assert!(
        violations[0].contains("compiler/tpd_span/Cargo.toml"),
        "{}",
        violations[0]
    );
    assert!(
        violations[0].contains("undeclared dependency edge `tpd_span -> tpd_missing`"),
        "{}",
        violations[0]
    );
}

#[test]
fn undeclared_dev_dependency_edge_is_rejected() {
    let temp = synthetic_workspace();
    let root = temp.path();
    let text = format!(
        "{}\n[dev-dependencies]\ntpd_missing = {{ workspace = true }}\n",
        manifest("tpd_span", &[])
    );
    write(&crate_dir(root, "tpd_span").join("Cargo.toml"), &text);
    let violations = tidy_root(root).expect("tidy root");
    assert_eq!(violations.len(), 1, "unexpected violations: {violations:?}");
    assert!(
        violations[0].contains("undeclared dependency edge `tpd_span -> tpd_missing`"),
        "{}",
        violations[0]
    );
}

#[test]
fn dependency_cycle_is_reported() {
    let temp = synthetic_workspace();
    let root = temp.path();
    write(
        &crate_dir(root, "tpd_diag").join("Cargo.toml"),
        &manifest("tpd_diag", &["tpd_span", "tpd_syntax"]),
    );
    let violations = tidy_root(root).expect("tidy root");
    assert_eq!(violations.len(), 2, "unexpected violations: {violations:?}");
    let cycle = violations
        .iter()
        .find(|violation| violation.starts_with("dependency cycle:"))
        .expect("dependency cycle violation");
    assert!(cycle.contains("tpd_diag"), "{cycle}");
    assert!(cycle.contains("tpd_syntax"), "{cycle}");
}
