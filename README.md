# TypePDX

TypePDX is a typed toolchain for Hearts of Iron IV PDX script. It parses script without
losing bytes, builds a whole-project model of a game installation and its mods, checks the
model against tables generated from the pinned CWTools configuration, and compiles the typed
`.tpd` source language into plain PDX files and overlay patches.

## What it provides

- **Lossless syntax.** `tpd_syntax` parses PDX script and CWTools `.cwt` config into a rowan
  concrete syntax tree. `print_verbatim` reproduces the input byte for byte; decoding is
  UTF-8 with a Latin-1 fallback so every byte sequence round-trips.
- **One owner per run.** `tpd_session` owns the pipeline (`Session → IndexedSession →
  ResolvedSession`). Every stage hands its product forward by value; the index parses each
  file once and resolution parses each script file once, reusing those trees for both walker
  passes and the call-graph/dataflow scan. Facts carry `FileId`/`FileSpan` handles and paths
  are resolved only when a report is rendered.
- **Typed schema.** `tpd_config` converts the pinned CWTools config into effects, triggers,
  modifiers, scopes, content types, enums, value sets, links, subtypes, cardinalities and
  complex enums, with a deterministic BLAKE3 digest. `Schema::index()` derives cached
  `ScopeId`/`ScopeSet` bitsets, classified `AtomRule`s and a `WellKnown` entry table without
  changing the serialized schema.
- **Project model.** `tpd_project` discovers the game install, mounts the game, DLC,
  integrated DLC and mod layers, resolves `replace_path` overlays and derives the world
  configuration space (game rules, DLCs, mods, version).
- **Resolution, checks and facts.** `tpd_index` extracts definitions; `tpd_resolve` collects
  references, flags, focus graphs, shape/cardinality facts, guard conditions, the scripted
  call graph and dataflow facts; `tpd_check` reports stable `TPD1xxx`–`TPD4xxx` diagnostics
  with suppression comments, `--deny` groups and strict modes. HIR is a flat arena of typed
  `HirId` handles — no syntax nodes are retained past lowering.
- **Analyses.** Jump/dispatch table, control-flow graphs and focus reachability live in
  `tpd_analysis`.
- **Editing and generation.** `tpd_edit` applies declarative merge/extend/replace/remove
  patches and generates game rules, on_actions, localisation, gfx and state overlays.
- **Typed language.** `tpd_lang` compiles `.tpd` declarations (focus trees, ideas, events,
  variants/slices, game rules, copies, typed references, extends, …) into PDX files.
- **CLI and caches.** `tpd_cli` exposes the `typepdx` binary with content-addressed caches
  (schema, index, per-source build) under `.typepdx/cache/` and `--no-cache` escape hatches.
  Project fingerprints are path/length/mtime metadata, so cache-key computation never reads
  project contents; `TYPEPDX_STATS=1` prints the run's parse/read counters.

## Build

```bash
git clone --recursive <repository>
cd LScript
cargo build -p tpd_cli
```

The executable is `target/debug/typepdx` (`typepdx.exe` on Windows). Run
`cargo xtask ci` for the full local check suite (format, clippy, tests, tidy, corpus and
committed schema/jump-table digests).

A schema is generated on demand from the pinned CWTools config
(`--config third_party/cwtools-hoi4-config/Config --lock third_party/cwtools.lock`) or
loaded from JSON with `--schema`.

## Quick start

```bash
typepdx check --game "<HOI4>" --config third_party/cwtools-hoi4-config/Config --limit 20
typepdx schema --config third_party/cwtools-hoi4-config/Config --lock third_party/cwtools.lock
typepdx reachability --game "<HOI4>"
typepdx build --src examples/tpd_demo.tpd --game "<HOI4>" --config third_party/cwtools-hoi4-config/Config
```

## Workspace layout

| Path | Contents |
|---|---|
| `compiler/` | the TypePDX crates (`tpd_span` … `tpd_cli`) |
| `xtask/` | `cargo xtask` development tasks |
| `docs/` | reference and internals documentation |
| `tests/` | committed fixtures and mini corpus |
| `third_party/cwtools-hoi4-config/` | pinned CWTools config submodule |
| `generated/` | committed schema and jump-table summaries used by CI |

Dependency direction, ownership rules and the enforced source/dependency budgets are
documented in [docs/internals/architecture.md](docs/internals/architecture.md) and
[docs/internals/ownership.md](docs/internals/ownership.md); agent conventions are in
[AGENTS.md](AGENTS.md).

## Documentation

- [Command line](docs/reference/cli.md)
- [Diagnostics](docs/reference/diagnostics.md)
- [Typed language](docs/reference/language.md)
- [Project model](docs/reference/project-model.md)
- [Schema](docs/reference/schema.md)
- [Syntax layer](docs/reference/syntax.md)
- [Ownership model](docs/internals/ownership.md)
- [Limitations](docs/limitations.md)

## License

Licensed under the Apache License, Version 2.0 ([LICENSE](LICENSE)). Third-party notices are
in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
