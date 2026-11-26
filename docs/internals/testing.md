# Testing

Tests live outside `src/`. The workspace gate is `cargo xtask ci`; this page describes the
layers and how to run them.

## Layers

| Layer | Location | What it guards |
|---|---|---|
| crate integration tests | `compiler/<crate>/tests/` | public API behaviour: parsers, schema, overlay, resolver, checker, language compiler, CLI, caches |
| session tests | `tpd_session/tests/session.rs` | stage ownership, stage-scoped parse reuse, include/dataflow options, reader injection |
| syntax property tests | `tpd_syntax/tests/property.rs` | byte-exact round-trip and parser termination on arbitrary bytes |
| fixtures | `tests/fixtures/pdx`, `tests/fixtures/cwt` | encodings (UTF-8, BOM, CRLF, Latin-1), comments, lists, operators, trivia |
| corpus harness | `tests/corpus/`, `cargo xtask corpus` | committed fixtures always; with `--game` a real installation |
| digest checks | `generated/*.summary.json` | schema and jump-table determinism |
| architecture fitness | `xtask/tests/tidy.rs` | source-size budgets, dependency allow-list and cycle rejection on synthetic workspaces |
| real-game tests | parts of `tpd_index`, `tpd_cli`, `tpd_project` | skipped automatically when no game install or CWTools submodule is present |

Every `compiler/<crate>` that has `src/` has a `tests/` directory; `cargo xtask tidy`
enforces this and rejects `#[cfg(test)]` modules in `src/`. It also enforces the size budgets
(600 lines for `src/`, 900 for `tests/`; `AGENTS.md` rule 14), the `tpd_*` dependency
allow-list and acyclicity; `xtask/tests/tidy.rs` exercises those rules against synthetic
workspace roots in tempdirs.

## Gate

`cargo xtask ci` runs, in order:

1. `cargo fmt --all -- --check`
2. `cargo clippy --workspace --all-targets -- -D warnings`
3. `cargo test --workspace`
4. `cargo xtask tidy` — forbidden lint/panic patterns, tests layout, source-size budgets,
   `tpd_*` dependency allow-list/cycles, no `reference/` clones, `AGENTS.md` present
5. `cargo xtask corpus` — committed fixture round-trips
6. `cargo xtask gen-schema --check` — schema digest equals `generated/schema.summary.json`
7. `cargo xtask jump-table --verify` — jump-table digest equals
   `generated/jump_table.summary.json`

CI additionally runs `cargo test --workspace` on Linux and Windows; the full corpus with a
game installation is a local-only step.

## Focused runs

```bash
cargo test -p tpd_check
cargo test -p tpd_lang
cargo test --workspace
cargo xtask corpus --game "<HOI4>"
```

Cache behaviour is covered by `compiler/tpd_cli/tests/cache.rs` (round-trip, corruption,
disabled caches, project fingerprint metadata) and `tests/cli.rs` (repeated `check` output
stability, `--no-cache` equivalence, per-source build replay and invalidation). `tests/cli.rs` also
covers the dataflow check group (`TPD4001` opt-in), `--baseline` filtering,
`--scope` filtering, `explain`, `cache status|clean`, SARIF output, `callgraph` dead-code
output, `fix` planning and `rename` preview/overlay apply; the checker dataflow group is
covered in `tpd_check/tests/check.rs`, the call graph/CFG in
`tpd_analysis/tests/analysis.rs`, and rename planning in `tpd_edit/tests/edit.rs`.

`tpd_session/tests/session.rs` pins the pipeline contract: indexing parses each indexed file
once, resolution parses each script file once and reuses the trees for both walker passes
and for the call graph/dataflow, cached indexes skip the index stage, `include` narrows
lowering, and dataflow facts are opt-in. The test uses an injected `CountingReader`, so a
stage that starts reading files again fails the counters. `TYPEPDX_STATS=1` prints the same
counters from the CLI for manual runs.

## Writing tests

Test the public API rather than internals; restructure an API instead of exposing internals
for a test. Use `tempfile` for filesystem fixtures and `tpd_project::MapEnvironment` for
deterministic environment variables. Real-game tests must skip (not fail) when the game or
the CWTools submodule is unavailable, and must not write into the repository or the game.
