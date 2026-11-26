# Agent instructions

Repository guide for coding agents. `docs/` is the user-facing documentation; this file
covers project conventions and verification.

## Repository layout

- `compiler/` — the TypePDX crates (crate table in `docs/internals/architecture.md`).
- `xtask/` — development tasks behind the `cargo xtask` alias.
- `docs/` — reference documentation (behaviour) and internals guide (implementation).
- `tests/` — committed fixtures and the mini corpus used without a game installation.
- `third_party/cwtools-hoi4-config/` — pinned CWTools config as a git submodule.
- `generated/` — committed schema/jump-table summaries used as CI digests.

Dependency direction: `tpd_span` is the base; `tpd_diag` sits on span and `tpd_syntax` on
span/diag; `tpd_config` sits on span/syntax, then `tpd_project` (config), `tpd_index`
(project) and `tpd_hir` (config/syntax); `tpd_resolve` and `tpd_analysis` consume
span/syntax/config/project/index/hir; scripted call-graph and dataflow facts are collected
by `tpd_resolve` next to resolution; `tpd_check` consumes diagnostics and resolve facts and
reads HIR scope keywords; `tpd_session` owns a run (`Session -> IndexedSession ->
ResolvedSession`) over span/syntax/config/project/index/resolve; `tpd_edit` depends on
syntax/config/project/index (rename planning);
`tpd_lang` is the `.tpd` front end over span/diag/syntax/config/project/index/hir;
`tpd_cli` builds its pipeline through `tpd_session` and may depend on every crate; `xtask`
sits on top. The exact per-crate allow-list is encoded in `xtask/src/tasks/tidy.rs`,
enforced by `cargo xtask tidy` and documented in rule 14. No dependency cycles.

## Build and verify

```bash
cargo xtask ci                  # fmt, clippy, tests, tidy, corpus, schema/jump-table digests
cargo xtask tidy                # repository rules as an automated check
cargo test --workspace
cargo xtask corpus --game "<HOI4>"   # full round-trip corpus, local only
cargo xtask gen-schema          # regenerate generated/schema.summary.json
cargo xtask jump-table          # regenerate generated/jump_table.summary.json
```

## Rules

1. **No lint exemptions.** Do not add `#[allow(...)]` or `#[expect(...)]`. Fix the code or
   the lint configuration; configuration changes need a documented reason in this file.
2. **No panicking production code.** `unwrap()`, `expect()`, `panic!`, `todo!` and
   `unimplemented!` are forbidden outside `tests/`. Return typed errors instead.
3. **Tests are separate.** All tests live in `compiler/<crate>/tests/` (integration level)
   or `xtask/tests/`. Never add `#[cfg(test)]` modules to `src/` files. Prefer testing the
   public API; restructure the API rather than exposing internals for tests.
4. **Ownership first.** Borrow by default. A run has one owner: `tpd_session` hands stage
   products forward by value and later stages borrow `&ResolvedSession`. Facts carry
   `FileSpan`/`FileId` handles, never copied path strings. Use `Name` for identifiers and
   `&str` for transient text; clone only semantic copies or thread-boundary data.
5. **Types over strings.** Use newtypes and enums (`Span`, `Name`, `Code`, `Scope`,
   `RuleShape`, ...) instead of bare `String`/`&str` where the domain permits it.
6. **Traits at boundaries.** Analyses, extractors, generators, checks and CLI commands
   implement traits (`Check`, `Extractor`, `Generator`, `Command`); registries are explicit
   lists, not giant `match` fallbacks.
7. **No scattered magic data.** Keyword/lookup tables live in one typed data module per
   concept with tests. Schema-derived facts come from `tpd_config`, never from duplicated
   literals in downstream crates.
8. **Exhaustive matches.** Avoid `_` arms when adding a variant should force a decision.
9. **Deterministic output.** Never iterate a `HashMap` to produce output; sort by explicit
   keys. Digests must stay reproducible.
10. **Docs with code.** Behaviour changes update `docs/reference/`; implementation changes
    update `docs/internals/`; new public items carry doc comments (`missing_docs` is denied).
11. **Work in small verified steps.** Run the focused tests after each change; commit only
    states where the workspace CI passes.
12. **Formatting.** `cargo fmt --all`; line width 100; do not mix reformatting into logic
    commits.
13. **Caches are additive.** Caches live under `.typepdx/cache/` and are keyed by content
    (config file contents, project fingerprint = sorted path/length/mtime, schema digest,
    options); never key them by time or by a whole-repository content hash that invalidates
    unrelated work. `check` reports are not cached.
14. **Architecture budgets are enforced.** `cargo xtask tidy` fails when a production file
    under `compiler/<crate>/src/` exceeds 600 lines, when a test file under
    `compiler/<crate>/tests/` exceeds 900 lines (tests get the larger budget; the 600-line
    cap has no exemption), when a compiler crate is missing from the allow-list below (or an
    allow-listed crate has no directory), when a `tpd_*` edge is declared outside it, or when
    the dependency graph has a cycle (the cycle is printed). Both `[dependencies]` and
    `[dev-dependencies]` are checked. Each crate may depend only on the crates listed
    (dependency names elide the `tpd_` prefix):
    - `tpd_span`: none
    - `tpd_diag`: span
    - `tpd_syntax`: span, diag
    - `tpd_config`: span, syntax
    - `tpd_project`: span, syntax, config
    - `tpd_index`: span, syntax, config, project
    - `tpd_hir`: span, syntax, config
    - `tpd_resolve`: span, syntax, config, project, index, hir
    - `tpd_analysis`: span, syntax, config, project, index, hir
    - `tpd_check`: span, diag, config, project, index, hir, resolve
    - `tpd_session`: span, syntax, config, project, index, resolve
    - `tpd_edit`: span, syntax, config, project, index
    - `tpd_lang`: span, diag, edit, syntax, config, project, index, hir
    - `tpd_cli`: every other crate
    The source of truth is `DEPENDENCY_ALLOW_LIST` in `xtask/src/tasks/tidy.rs`; keep this
    list, that constant and `docs/internals/architecture.md` in sync. `xtask` sits on top of
    the compiler crates and is not part of the allow-list.

## Comments

Comments explain *why* a decision exists or why a non-obvious trade-off was chosen. Do not
restate what the code already says. Document invariants and the cost/ownership reason for
clones or allocations.

## Commit style

Commits are atomic, describe the behavioural or structural intent in the imperative mood,
and keep pure moves/renames separate from behaviour changes. Every commit leaves the
workspace building and tested.
