//! Development tasks behind `cargo xtask`.
//!
//! Tasks are implemented by invoking the workspace tooling that ships with the project:
//! `cargo` for formatting/lints/tests and the `typepdx` CLI library for schema, jump-table
//! and corpus work. No task mutates project content except `gen-schema`/`jump-table`
//! rewriting the committed summaries on request.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

/// Workspace root (the directory containing this crate).
fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
}

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match run(&arguments) {
        Ok(code) => ExitCode::from(code),
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::from(2)
        }
    }
}

fn run(arguments: &[String]) -> Result<u8, String> {
    let Some(command) = arguments.first().map(String::as_str) else {
        return Err(usage());
    };
    let rest = &arguments[1..];
    match command {
        "ci" => ci(),
        "tidy" => tidy(),
        "corpus" => corpus(rest),
        "gen-schema" => gen_schema(rest),
        "jump-table" => jump_table(rest),
        "doctor" => doctor(),
        "bench" => bench(rest),
        other => Err(format!("unknown task `{other}`\n\n{}", usage())),
    }
}

fn usage() -> String {
    "usage: cargo xtask <ci|tidy|corpus|gen-schema|jump-table|doctor|bench>".to_owned()
}

fn cargo(arguments: &[&str]) -> Result<u8, String> {
    let status = Command::new("cargo")
        .args(arguments)
        .current_dir(workspace_root())
        .status()
        .map_err(|error| format!("cannot run cargo: {error}"))?;
    Ok(u8::try_from(status.code().unwrap_or(1)).unwrap_or(1))
}

/// Runs the `typepdx` CLI in-process and forwards its output.
fn typepdx(arguments: &[String]) -> Result<i32, String> {
    let mut argv: Vec<&str> = Vec::with_capacity(arguments.len() + 1);
    argv.push("typepdx");
    argv.extend(arguments.iter().map(String::as_str));
    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = tpd_cli::run_with(&argv, &mut out, &mut err).map_err(|error| error.to_string())?;
    let _ = std::io::stdout().write_all(&out);
    let _ = std::io::stderr().write_all(&err);
    Ok(code)
}

fn ci() -> Result<u8, String> {
    let steps: &[(&str, &[&str])] = &[
        ("format", &["fmt", "--all", "--", "--check"]),
        (
            "clippy",
            &[
                "clippy",
                "--workspace",
                "--all-targets",
                "--",
                "-D",
                "warnings",
            ],
        ),
        ("tests", &["test", "--workspace"]),
    ];
    for (name, arguments) in steps {
        eprintln!("==> {name}");
        if cargo(arguments)? != 0 {
            return Ok(1);
        }
    }
    eprintln!("==> tidy");
    if tidy()? != 0 {
        return Ok(1);
    }
    eprintln!("==> corpus self-test");
    if corpus(&[])? != 0 {
        return Ok(1);
    }
    eprintln!("==> schema summary");
    if gen_schema(&["--check".to_owned()])? != 0 {
        return Ok(1);
    }
    eprintln!("==> jump table");
    if jump_table(&["--verify".to_owned()])? != 0 {
        return Ok(1);
    }
    Ok(0)
}

fn config_path() -> PathBuf {
    workspace_root().join("third_party/cwtools-hoi4-config/Config")
}

fn lock_path() -> PathBuf {
    workspace_root().join("third_party/cwtools.lock")
}

fn gen_schema(arguments: &[String]) -> Result<u8, String> {
    let config =
        argument_value(arguments, "--config").unwrap_or_else(|| path_string(&config_path()));
    let lock = argument_value(arguments, "--lock").unwrap_or_else(|| path_string(&lock_path()));
    let out = argument_value(arguments, "--out")
        .unwrap_or_else(|| path_string(&workspace_root().join("target/schema.json")));
    let summary_out = argument_value(arguments, "--summary-out")
        .unwrap_or_else(|| path_string(&workspace_root().join("target/schema.summary.json")));
    let verify = arguments.iter().any(|argument| argument == "--check")
        || arguments.iter().any(|argument| argument == "--verify");
    // Regenerating/verifying the committed summary must not read a stale schema cache:
    // cache keys cover config contents, not generator code changes.
    let code = typepdx(&[
        "schema".to_owned(),
        "--config".to_owned(),
        config,
        "--lock".to_owned(),
        lock,
        "--out".to_owned(),
        out,
        "--summary".to_owned(),
        summary_out.clone(),
        "--no-cache".to_owned(),
    ])?;
    if code != 0 {
        return Ok(1);
    }
    if verify {
        let committed = workspace_root().join("generated/schema.summary.json");
        if !committed.is_file() {
            eprintln!(
                "error: {} is missing; run `cargo xtask gen-schema` to regenerate it",
                committed.display()
            );
            return Ok(1);
        }
        let built = read_digest(Path::new(&summary_out), "digest")?;
        let committed_digest = read_digest(&committed, "digest")?;
        if built != committed_digest {
            eprintln!("error: schema digest mismatch: built {built}, committed {committed_digest}");
            return Ok(1);
        }
        println!("schema digest matches generated/schema.summary.json");
    }
    Ok(0)
}

fn jump_table(arguments: &[String]) -> Result<u8, String> {
    let config =
        argument_value(arguments, "--config").unwrap_or_else(|| path_string(&config_path()));
    let lock = argument_value(arguments, "--lock").unwrap_or_else(|| path_string(&lock_path()));
    let out = argument_value(arguments, "--out")
        .unwrap_or_else(|| path_string(&workspace_root().join("target/jump_table.json")));
    let summary_out = argument_value(arguments, "--summary-out")
        .unwrap_or_else(|| path_string(&workspace_root().join("target/jump_table.summary.json")));
    let verify = arguments.iter().any(|argument| argument == "--verify");
    let mut argv = vec![
        "jump-table".to_owned(),
        "--config".to_owned(),
        config,
        "--lock".to_owned(),
        lock,
        "--out".to_owned(),
        out,
        "--summary-out".to_owned(),
        summary_out.clone(),
        "--no-cache".to_owned(),
    ];
    let verify_path = workspace_root().join("generated/jump_table.summary.json");
    if verify {
        argv.push("--verify".to_owned());
        argv.push(path_string(&verify_path));
    }
    let code = typepdx(&argv)?;
    if code != 0 {
        return Ok(1);
    }
    if verify {
        println!("jump table digest matches generated/jump_table.summary.json");
    }
    Ok(0)
}

fn read_digest(path: &Path, key: &str) -> Result<String, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|error| format!("cannot read `{}`: {error}", path.display()))?;
    let value: serde_json::Value = serde_json::from_str(&text)
        .map_err(|error| format!("invalid JSON in `{}`: {error}", path.display()))?;
    value
        .get(key)
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| format!("`{}` has no `{key}` field", path.display()))
}

fn corpus(arguments: &[String]) -> Result<u8, String> {
    let mut failures = 0_usize;
    let fixtures = workspace_root().join("tests/fixtures");
    failures = failures.saturating_add(verify_directory(&fixtures.join("pdx"), false)?);
    failures = failures.saturating_add(verify_directory(&fixtures.join("cwt"), true)?);
    if let Some(game) = argument_value(arguments, "--game") {
        let game = PathBuf::from(game);
        for directory in ["common", "events", "history"] {
            failures = failures.saturating_add(verify_directory(&game.join(directory), false)?);
        }
    }
    if failures > 0 {
        eprintln!("{failures} file(s) failed to round-trip");
        return Ok(1);
    }
    println!("corpus: all files round-trip");
    Ok(0)
}

fn verify_directory(directory: &Path, cwt: bool) -> Result<usize, String> {
    let mut files = Vec::new();
    collect_files(directory, &mut files);
    files.sort();
    files.retain(|path| {
        path.extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension == "txt" || extension == "cwt")
    });
    if files.is_empty() {
        return Ok(0);
    }
    let mut failures = 0_usize;
    for chunk in files.chunks(64) {
        let mut argv = vec!["verify".to_owned()];
        if cwt {
            argv.push("--cwt".to_owned());
        }
        argv.extend(chunk.iter().map(|path| path_string(path)));
        let code = typepdx(&argv)?;
        if code != 0 {
            failures = failures.saturating_add(code.unsigned_abs() as usize);
        }
    }
    Ok(failures)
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

fn tidy() -> Result<u8, String> {
    let violations = xtask::tasks::tidy::tidy_root(&workspace_root())?;
    if violations.is_empty() {
        println!("tidy: no violations");
        Ok(0)
    } else {
        for violation in &violations {
            eprintln!("tidy: {violation}");
        }
        Ok(1)
    }
}

fn doctor() -> Result<u8, String> {
    println!("workspace: {}", workspace_root().display());
    run_verbose("rustc", &["--version"]);
    run_verbose("cargo", &["--version"]);
    match tpd_project::discover_game_install(&tpd_project::ProcessEnvironment) {
        Some(install) => println!(
            "game: {} ({})",
            install.root.display(),
            install
                .version
                .as_ref()
                .map_or_else(|| "unknown".to_owned(), ToString::to_string)
        ),
        None => println!("game: not discovered (set HOI4_DIR or --game)"),
    }
    for summary in [
        "generated/schema.summary.json",
        "generated/jump_table.summary.json",
    ] {
        let path = workspace_root().join(summary);
        match std::fs::read_to_string(&path) {
            Ok(text) => {
                let digest = serde_json::from_str::<serde_json::Value>(&text)
                    .ok()
                    .and_then(|value| {
                        value
                            .get("digest")
                            .or_else(|| value.get("hash"))
                            .and_then(serde_json::Value::as_str)
                            .map(str::to_owned)
                    })
                    .unwrap_or_else(|| "<unknown>".to_owned());
                println!("{summary}: {digest}");
            }
            Err(_) => println!("{summary}: missing"),
        }
    }
    Ok(0)
}

fn run_verbose(program: &str, arguments: &[&str]) {
    match Command::new(program)
        .args(arguments)
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status()
    {
        Ok(_) => {}
        Err(error) => eprintln!("cannot run {program}: {error}"),
    }
}

fn argument_value(arguments: &[String], name: &str) -> Option<String> {
    arguments
        .iter()
        .position(|argument| argument == name)
        .and_then(|index| arguments.get(index.saturating_add(1)).cloned())
}

/// Runs the current pipeline on representative inputs and prints average timings.
///
/// The task is a development aid, not a CI gate: wall-clock numbers vary per machine. The
/// deterministic performance contracts are the `SessionStats` counters and allocation/type
/// size budgets covered by integration tests.
fn bench(arguments: &[String]) -> Result<u8, String> {
    let iterations = argument_value(arguments, "--iterations")
        .and_then(|value| value.parse::<u32>().ok())
        .unwrap_or(5)
        .clamp(1, 50);
    let mut rows: Vec<(&str, u32, f64)> = Vec::new();

    let synthetic = workspace_root().join("tests/corpus/pdx/synthetic.txt");
    if synthetic.is_file() {
        let path = path_string(&synthetic);
        rows.push(measure("verify synthetic", iterations, || {
            typepdx_capture(&["verify".to_owned(), path.clone()])
        })?);
    }

    let config = config_path();
    let lock = lock_path();
    if config.is_dir() {
        rows.push(measure("schema", iterations.min(3), || {
            typepdx_capture(&[
                "schema".to_owned(),
                "--config".to_owned(),
                path_string(&config),
                "--lock".to_owned(),
                path_string(&lock),
                "--out".to_owned(),
                path_string(&workspace_root().join("target/bench-schema.json")),
                "--summary".to_owned(),
                path_string(&workspace_root().join("target/bench-schema.summary.json")),
            ])
        })?);
        if let Some(game) = argument_value(arguments, "--game") {
            rows.push(measure("check cold", iterations.min(3), || {
                typepdx_capture(&[
                    "check".to_owned(),
                    "--game".to_owned(),
                    game.clone(),
                    "--config".to_owned(),
                    path_string(&config),
                    "--no-cache".to_owned(),
                    "--limit".to_owned(),
                    "0".to_owned(),
                ])
            })?);
        }
    }

    if rows.is_empty() {
        return Err("bench: no inputs found (fixtures or CWTools config missing)".to_owned());
    }
    println!("{:<20} {:>4} {:>12}", "case", "n", "avg ms");
    for (name, runs, millis) in &rows {
        println!("{name:<20} {runs:>4} {millis:>12.2}");
    }
    Ok(0)
}

fn measure(
    name: &'static str,
    iterations: u32,
    mut run: impl FnMut() -> Result<(), String>,
) -> Result<(&'static str, u32, f64), String> {
    use std::time::Instant;

    run()?;
    let start = Instant::now();
    for _ in 0..iterations {
        run()?;
    }
    let elapsed = start.elapsed().as_secs_f64() * 1000.0;
    let average = elapsed / f64::from(iterations);
    Ok((name, iterations, average))
}

/// Runs the CLI in-process and discards its output, for timing.
fn typepdx_capture(arguments: &[String]) -> Result<(), String> {
    let mut argv: Vec<&str> = Vec::with_capacity(arguments.len() + 1);
    argv.push("typepdx");
    argv.extend(arguments.iter().map(String::as_str));
    let mut out = Vec::new();
    let mut err = Vec::new();
    tpd_cli::run_with(&argv, &mut out, &mut err).map_err(|error| error.to_string())?;
    Ok(())
}

fn path_string(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}
