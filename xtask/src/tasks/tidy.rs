//! Repository fitness checks behind `cargo xtask tidy`.
//!
//! Every rule is a function over a workspace root, so the integration tests under
//! `xtask/tests/` can point the checks at synthetic layouts instead of mutating the real tree.
//! [`tidy_root`] aggregates the rules; the size and dependency helpers are public so a failing
//! rule can be asserted on its own.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// Maximum line count for a production file under `compiler/<crate>/src/`.
pub const SRC_LINE_BUDGET: usize = 600;

/// Maximum line count for a test file under `compiler/<crate>/tests/`.
pub const TEST_LINE_BUDGET: usize = 900;

/// Approved cross-crate edges of the compiler DAG.
///
/// A crate may declare a `tpd_*` dependency (in `[dependencies]` or `[dev-dependencies]`) only
/// on a crate listed here. This table is the single source of truth for the dependency section
/// of `docs/internals/architecture.md` and rule 14 of `AGENTS.md`; adding an edge requires
/// updating all three deliberately.
pub const DEPENDENCY_ALLOW_LIST: &[(&str, &[&str])] = &[
    ("tpd_span", &[]),
    ("tpd_diag", &["tpd_span"]),
    ("tpd_syntax", &["tpd_diag", "tpd_span"]),
    ("tpd_config", &["tpd_span", "tpd_syntax"]),
    ("tpd_project", &["tpd_config", "tpd_span", "tpd_syntax"]),
    (
        "tpd_index",
        &["tpd_config", "tpd_project", "tpd_span", "tpd_syntax"],
    ),
    ("tpd_hir", &["tpd_config", "tpd_span", "tpd_syntax"]),
    (
        "tpd_resolve",
        &[
            "tpd_config",
            "tpd_hir",
            "tpd_index",
            "tpd_project",
            "tpd_span",
            "tpd_syntax",
        ],
    ),
    (
        "tpd_analysis",
        &[
            "tpd_config",
            "tpd_hir",
            "tpd_index",
            "tpd_project",
            "tpd_span",
            "tpd_syntax",
        ],
    ),
    (
        "tpd_check",
        &[
            "tpd_config",
            "tpd_diag",
            "tpd_hir",
            "tpd_index",
            "tpd_project",
            "tpd_resolve",
            "tpd_span",
        ],
    ),
    (
        "tpd_session",
        &[
            "tpd_config",
            "tpd_index",
            "tpd_project",
            "tpd_resolve",
            "tpd_span",
            "tpd_syntax",
        ],
    ),
    (
        "tpd_edit",
        &[
            "tpd_config",
            "tpd_index",
            "tpd_project",
            "tpd_span",
            "tpd_syntax",
        ],
    ),
    (
        "tpd_lang",
        &[
            "tpd_config",
            "tpd_diag",
            "tpd_edit",
            "tpd_hir",
            "tpd_index",
            "tpd_project",
            "tpd_span",
            "tpd_syntax",
        ],
    ),
    (
        "tpd_cli",
        &[
            "tpd_analysis",
            "tpd_check",
            "tpd_config",
            "tpd_diag",
            "tpd_edit",
            "tpd_hir",
            "tpd_index",
            "tpd_lang",
            "tpd_project",
            "tpd_resolve",
            "tpd_session",
            "tpd_span",
            "tpd_syntax",
        ],
    ),
];

/// Constructs forbidden in compiler production code by rules 1 and 2 of `AGENTS.md`.
const FORBIDDEN_PATTERNS: &[&str] = &[
    "#[allow(",
    "#[expect(",
    "#![allow(",
    "#![expect(",
    "#[cfg(test)]",
    ".unwrap()",
    "panic!(",
    "todo!(",
    "unimplemented!(",
    "dbg!(",
];

/// Runs every repository rule and returns the violations in deterministic order.
pub fn tidy_root(root: &Path) -> Result<Vec<String>, String> {
    let mut violations = source_lint_violations(root)?;
    violations.extend(source_size_violations(root)?);
    violations.extend(dependency_violations(root)?);
    let reference = root.join("reference");
    if reference.is_dir() {
        violations.push(format!(
            "{}: read-only reference clones must not be present",
            relative_display(root, &reference)
        ));
    }
    if !root.join("AGENTS.md").is_file() {
        violations.push("AGENTS.md is missing at the workspace root".to_owned());
    }
    Ok(violations)
}

/// Reports source files over the 600/900-line budgets, as `path: lines`.
pub fn source_size_violations(root: &Path) -> Result<Vec<String>, String> {
    let mut violations = Vec::new();
    for crate_dir in compiler_crates(root)? {
        let src = crate_dir.join("src");
        check_line_budget(root, &src, "src", SRC_LINE_BUDGET, &mut violations)?;
        let tests = crate_dir.join("tests");
        check_line_budget(root, &tests, "test", TEST_LINE_BUDGET, &mut violations)?;
    }
    Ok(violations)
}

/// Reports `tpd_*` dependency edges outside [`DEPENDENCY_ALLOW_LIST`] and dependency cycles.
pub fn dependency_violations(root: &Path) -> Result<Vec<String>, String> {
    let mut violations = Vec::new();
    let crate_dirs = compiler_crates(root)?;
    let present: BTreeSet<&str> = crate_dirs
        .iter()
        .filter_map(|crate_dir| crate_dir.file_name().and_then(|name| name.to_str()))
        .collect();
    let mut graph: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for crate_dir in &crate_dirs {
        let Some(name) = crate_dir.file_name().and_then(|name| name.to_str()) else {
            violations.push(format!(
                "{}: compiler crate directory is not valid UTF-8",
                relative_display(root, crate_dir)
            ));
            continue;
        };
        let manifest = crate_dir.join("Cargo.toml");
        if !manifest.is_file() {
            violations.push(format!(
                "{}: compiler crate has no Cargo.toml",
                relative_display(root, crate_dir)
            ));
            continue;
        }
        let dependencies = declared_tpd_dependencies(&read_text(&manifest)?);
        let location = relative_display(root, &manifest);
        match allowed_dependencies(name) {
            Some(allowed) => {
                for dependency in &dependencies {
                    if !allowed.contains(&dependency.as_str()) {
                        violations.push(format!(
                            "{location}: undeclared dependency edge `{name} -> {dependency}`"
                        ));
                    }
                }
            }
            None => violations.push(format!(
                "{location}: crate `{name}` is missing from the dependency allow-list"
            )),
        }
        graph.insert(name.to_owned(), dependencies);
    }
    for &(name, _) in DEPENDENCY_ALLOW_LIST {
        if !present.contains(name) {
            violations.push(format!(
                "compiler/{name}: allow-listed crate has no directory"
            ));
        }
    }
    if let Some(cycle) = find_cycle(&graph) {
        violations.push(format!("dependency cycle: {}", cycle.join(" -> ")));
    }
    Ok(violations)
}

/// Applies rules 1-3 of `AGENTS.md` to compiler production sources.
fn source_lint_violations(root: &Path) -> Result<Vec<String>, String> {
    let mut violations = Vec::new();
    for crate_dir in compiler_crates(root)? {
        let src = crate_dir.join("src");
        if !src.is_dir() {
            continue;
        }
        if !has_rust_files(&crate_dir.join("tests")) {
            violations.push(format!(
                "{}: crate has src/ but no tests/ files",
                relative_display(root, &crate_dir)
            ));
        }
        let mut sources = Vec::new();
        collect_files(&src, &mut sources);
        sources.sort();
        for source in &sources {
            if !is_rust_file(source) {
                continue;
            }
            let text = read_text(source)?;
            for (index, line) in text.lines().enumerate() {
                let line_number = index.saturating_add(1);
                for pattern in FORBIDDEN_PATTERNS {
                    if line.contains(pattern) {
                        violations.push(format!(
                            "{}:{line_number}: forbidden `{pattern}`",
                            relative_display(root, source)
                        ));
                    }
                }
                if line.contains(".expect(") && line.contains('"') && !line.contains("self.expect(")
                {
                    violations.push(format!(
                        "{}:{line_number}: forbidden `expect` call",
                        relative_display(root, source)
                    ));
                }
            }
        }
    }
    Ok(violations)
}

/// Counts the lines of every Rust file below `directory` and reports those over `budget`.
fn check_line_budget(
    root: &Path,
    directory: &Path,
    label: &str,
    budget: usize,
    violations: &mut Vec<String>,
) -> Result<(), String> {
    if !directory.is_dir() {
        return Ok(());
    }
    let mut files = Vec::new();
    collect_files(directory, &mut files);
    files.sort();
    for file in &files {
        if !is_rust_file(file) {
            continue;
        }
        let lines = read_text(file)?.lines().count();
        if lines > budget {
            violations.push(format!(
                "{}: {lines} lines (over {label} budget {budget})",
                relative_display(root, file)
            ));
        }
    }
    Ok(())
}

/// Returns the compiler crate directories under `root`, sorted by path.
fn compiler_crates(root: &Path) -> Result<Vec<PathBuf>, String> {
    let compiler = root.join("compiler");
    let entries = std::fs::read_dir(&compiler)
        .map_err(|error| format!("cannot read `{}`: {error}", compiler.display()))?;
    let mut crate_dirs: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    crate_dirs.sort();
    Ok(crate_dirs)
}

/// Returns the allowed dependencies of `crate_name`, or `None` when the crate is unlisted.
fn allowed_dependencies(crate_name: &str) -> Option<&'static [&'static str]> {
    DEPENDENCY_ALLOW_LIST
        .iter()
        .find(|entry| entry.0 == crate_name)
        .map(|entry| entry.1)
}

/// Collects the `tpd_*` keys of the `[dependencies]` and `[dev-dependencies]` tables.
///
/// The workspace keeps flat entries (`name = { workspace = true }`), but dotted keys and
/// `[dependencies.name]` tables are accepted too so a manifest rewrite cannot silently drop an
/// edge from the graph.
fn declared_tpd_dependencies(manifest: &str) -> Vec<String> {
    let mut dependencies = Vec::new();
    let mut in_dependency_table = false;
    for raw_line in manifest.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') {
            in_dependency_table = line == "[dependencies]" || line == "[dev-dependencies]";
            if let Some(name) = dependency_table_name(line) {
                push_tpd_dependency(&mut dependencies, name);
            }
            continue;
        }
        if !in_dependency_table {
            continue;
        }
        if let Some((key, _value)) = line.split_once('=') {
            let key = key.trim().trim_matches('"');
            let name = key.split('.').next().unwrap_or(key);
            push_tpd_dependency(&mut dependencies, name);
        }
    }
    dependencies.sort();
    dependencies
}

/// Extracts the dependency name of a `[dependencies.name]` section header.
fn dependency_table_name(header: &str) -> Option<&str> {
    let inner = header.strip_prefix('[')?.strip_suffix(']')?;
    inner
        .strip_prefix("dependencies.")
        .or_else(|| inner.strip_prefix("dev-dependencies."))
}

fn push_tpd_dependency(dependencies: &mut Vec<String>, name: &str) {
    if name.starts_with("tpd_") && !dependencies.iter().any(|existing| existing == name) {
        dependencies.push(name.to_owned());
    }
}

/// Returns the first dependency cycle as a closed path, or `None` for an acyclic graph.
fn find_cycle(graph: &BTreeMap<String, Vec<String>>) -> Option<Vec<String>> {
    let mut states: BTreeMap<String, VisitState> = BTreeMap::new();
    let mut path: Vec<String> = Vec::new();
    for node in graph.keys() {
        if states.contains_key(node) {
            continue;
        }
        if let Some(cycle) = visit(node, graph, &mut states, &mut path) {
            return Some(cycle);
        }
    }
    None
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum VisitState {
    Visiting,
    Done,
}

fn visit(
    node: &str,
    graph: &BTreeMap<String, Vec<String>>,
    states: &mut BTreeMap<String, VisitState>,
    path: &mut Vec<String>,
) -> Option<Vec<String>> {
    match states.get(node) {
        Some(VisitState::Done) => return None,
        Some(VisitState::Visiting) => {
            let start = path
                .iter()
                .position(|entry| entry == node)
                .unwrap_or_default();
            let mut cycle: Vec<String> = path.iter().skip(start).cloned().collect();
            cycle.push(node.to_owned());
            return Some(cycle);
        }
        None => {}
    }
    states.insert(node.to_owned(), VisitState::Visiting);
    path.push(node.to_owned());
    if let Some(neighbours) = graph.get(node) {
        for neighbour in neighbours {
            if let Some(cycle) = visit(neighbour, graph, states, path) {
                return Some(cycle);
            }
        }
    }
    path.pop();
    states.insert(node.to_owned(), VisitState::Done);
    None
}

fn collect_files(directory: &Path, files: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        if path.is_dir() {
            collect_files(&path, files);
        } else {
            files.push(path);
        }
    }
}

fn has_rust_files(directory: &Path) -> bool {
    let mut files = Vec::new();
    collect_files(directory, &mut files);
    files.iter().any(|path| is_rust_file(path))
}

fn is_rust_file(path: &Path) -> bool {
    path.extension().and_then(|extension| extension.to_str()) == Some("rs")
}

fn read_text(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path)
        .map_err(|error| format!("cannot read `{}`: {error}", path.display()))
}

/// Renders `path` relative to `root` with `/` separators, so reports are host independent.
fn relative_display(root: &Path, path: &Path) -> String {
    let relative = path.strip_prefix(root).unwrap_or(path);
    relative
        .components()
        .map(|component| component.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}
