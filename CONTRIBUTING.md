# Contributing to TypePDX

TypePDX is a Rust workspace. This page describes setup, checks and invariants;
[docs/internals/architecture.md](docs/internals/architecture.md) explains how the crates fit
together and [AGENTS.md](AGENTS.md) lists the engineering rules enforced in review.

## Prerequisites

- Rust 1.96 or newer (edition 2024). `rust-toolchain.toml` selects the stable channel and
  installs the `rustfmt` and `clippy` components.
- `git`, with submodules initialised (`git submodule update --init --recursive`).
- Optional: a Hearts of Iron IV installation for the real-game corpus and index tests.

## Build and test

```bash
cargo build -p tpd_cli
cargo xtask ci          # fmt, clippy, tests, tidy, corpus, schema/jump-table digests
cargo test --workspace
```

`cargo xtask ci` is the review gate: it must pass before a commit is pushed. The commit
checked-in `generated/schema.summary.json` and `generated/jump_table.summary.json` are
digest contracts; regenerate them with `cargo xtask gen-schema` and
`cargo xtask jump-table` when schema generation changes, and commit the regenerated files
together with the change.

Caches written by tests and the CLI live under `.typepdx/cache/` and are ignored by git; set
`TYPEPDX_CACHE_DIR` to relocate them.

## Rules

- No lint exemptions (`#[allow]`, `#[expect]`, lint configuration overrides).
- No panicking production code (`unwrap`, `expect`, `panic!`, `todo!`, `unimplemented!`)
  outside tests.
- All tests live in `compiler/<crate>/tests/` or `xtask/tests/`; never in `src/`.
- Ownership first: a run has one owner (`tpd_session`), facts carry `FileId`/`FileSpan`
  handles, identifiers are `Name`, and clones are reserved for semantic copies or cache
  entries.
- Deterministic output: sort by explicit keys before rendering or hashing; diagnostics break
  ties by message so same-site findings stay byte-stable.
- Behaviour changes update `docs/reference/`; implementation changes update
  `docs/internals/`.
- Do not add read-only clones of other projects (rustc, ruff, …) to the repository.

`cargo xtask tidy` additionally enforces the budgets from [AGENTS.md](AGENTS.md) rule 14:
production files at most 600 lines, test files at most 900, a per-crate `tpd_*` dependency
allow-list and an acyclic dependency graph. See [AGENTS.md](AGENTS.md) for the complete rule
list and commit style.

## Testing layers

- Integration tests per crate cover the public API (parsers, overlays, resolver, checker,
  language compiler, CLI, caches).
- `tpd_session/tests/session.rs` pins the single-parse pipeline with an injected counting
  reader; `cargo xtask corpus` verifies byte-exact round-tripping of the committed fixtures,
  and with `--game <DIR>` it walks a real installation.
- Real-game tests are skipped automatically when no installation or CWTools submodule is
  available, so CI runs without game files.

## Documentation

`docs/reference/` documents observable behaviour (CLI, diagnostics, language, project,
schema, syntax). `docs/internals/` documents crate layout, provenance and testing. Write
statements of fact about the current implementation, not change history.
