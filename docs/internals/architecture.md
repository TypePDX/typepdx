# Architecture

TypePDX turns PDX script into a typed, checked model and compiles `.tpd` sources back into
PDX files. This page describes the pipeline, crate boundaries and cross-crate invariants.
Behaviour is documented in [docs/reference/](../reference/); test layers in
[testing.md](testing.md); the ownership model (sessions, file handles, boundary copies) in
[ownership.md](ownership.md).

## Pipeline

```text
bytes ──tpd_span──▶ decoded text ──tpd_syntax──▶ CST/AST
                                      │
CWTools config ──tpd_config──▶ Schema  │
                                      ▼
game + mods ──tpd_project──▶ Project (overlay, world space)
                                      │
                                      ├──tpd_index──▶ ContentDb (definitions, loc, gfx)
                                      ▼
                              Lowerer (tpd_hir: contexts/scopes/shapes)
                                      │
                                      ├──tpd_resolve──▶ ResolvedProject
                                      │        │        call graph, dataflow facts
                                      │        ├──tpd_check    ──▶ TPD diagnostics
                                      │        └──tpd_analysis ──▶ jump table, CFG, reachability
                                      │
.tpd source ──tpd_lang──▶ generated files / overlay patches
                                      │
                                      └──tpd_cli──▶ text/JSON reports, layered caches
```

## Crates

| Crate | Responsibility |
|---|---|
| `tpd_span` | `Name` (`Arc<str>`), `Span`, `FileId`/`FileSpan` handles, encodings, `SourceText`, `LineIndex` |
| `tpd_diag` | the single `Diagnostic`/`Code`/`Severity`/`DiagnosticSite` vocabulary, repair data and suggestion matching |
| `tpd_syntax` | lossless lexer, parser, CST/AST facade, verbatim printer, formatter |
| `tpd_config` | CWTools model → schema tables (effects, triggers, types, subtypes, cardinalities, complex enums, …) |
| `tpd_project` | discovery, layers/overlay, `FileTable`/`FileReader`, mod descriptors, world dimensions and clauses |
| `tpd_index` | definition extraction (schema paths, localisation, gfx), complex-enum value extraction, duplicates, content stats |
| `tpd_hir` | schema-aware lowering into a flat `HirArena` (context, scope, call kind, block roles) with Copy `HirId` handles and no retained syntax nodes |
| `tpd_resolve` | two-pass resolver: calls, scopes, references, shapes, cardinalities, flags, focus graphs, guards, scripted call graph and dataflow facts |
| `tpd_session` | run owner: `Session → IndexedSession → ResolvedSession`, index/resolve work counters, stage-scoped parse reuse |
| `tpd_check` | `Check` trait registry, suppression comments, deny groups, strict policy, report stats |
| `tpd_analysis` | dispatch table, CFG builder, focus reachability (including shared-focus inclusions) |
| `tpd_edit` | PDX document IR, declarative patch engine, concrete generators |
| `tpd_lang` | `.tpd` front end and compiler (validation, variants/slices, typed refs, extends, renderers); emits the same `tpd_diag` diagnostics as the checker |
| `tpd_cli` | clap commands, text/JSON rendering, content-addressed caches |

Dependency direction (enforced by `cargo xtask tidy`, which parses every
`compiler/*/Cargo.toml` `[dependencies]` and `[dev-dependencies]`, rejects edges outside this
table and prints dependency cycles; the `tpd_` prefix is elided in the cells):

| Crate | May depend on |
|---|---|
| `tpd_span` | none |
| `tpd_diag` | span |
| `tpd_syntax` | span, diag |
| `tpd_config` | span, syntax |
| `tpd_project` | span, syntax, config |
| `tpd_index` | span, syntax, config, project |
| `tpd_hir` | span, syntax, config |
| `tpd_resolve` | span, syntax, config, project, index, hir |
| `tpd_analysis` | span, syntax, config, project, index, hir |
| `tpd_check` | span, diag, config, project, index, hir, resolve |
| `tpd_session` | span, syntax, config, project, index, resolve |
| `tpd_edit` | span, syntax, config, project, index |
| `tpd_lang` | span, diag, edit, syntax, config, project, index, hir |
| `tpd_cli` | every other crate |

`tpd_session` owns a run (`Session -> IndexedSession -> ResolvedSession`) and hands stage
products forward; `tpd_check` consumes diagnostics and resolve facts and reads HIR scope
keywords; `tpd_edit` plans renames over syntax/config/project/index;
`tpd_lang` is the `.tpd` front end over syntax/config/project/index/hir plus span/diag; it
uses the `tpd_edit` PDX IR to hold every parsed `.tpd` body (parsed once by the `.tpd`
parser, then consumed by validation, rendering and `extend` planning);
`tpd_cli` builds its pipeline through `tpd_session`; `xtask` sits on top of the compiler
crates and is not part of this table. No cycles exist; `cargo xtask tidy` also enforces the
600-line production and 900-line test budgets from [AGENTS.md](../../AGENTS.md) rule 14, the
no-`#[allow]`/`#[expect]`/inline-`#[cfg(test)]` rules, and the ban on panicking production
calls.

## Ownership rules

- A run has one owner: `tpd_session::Session` hands the stage products forward by value
  (`IndexedSession`, then `ResolvedSession`). Later stages borrow `&ResolvedSession`; they do
  not re-read project files or keep a second copy of `Schema`.
- Indexing parses each indexed file once; resolution parses each script file once, lowers it
  into a flat `HirArena` (Copy `HirId` handles, parent links, spans/operators/focus context
  captured during lowering), reuses the trees for both walker passes and for the
  call-graph/dataflow scan, and drops both before returning. No stage retains whole-project
  CSTs or HIR, and no HIR type holds a `SyntaxNode`.
- `Name` is `Arc<str>`: identifiers are cheap to clone and compared by value. Shared
  identifiers are preferred over re-allocating strings at boundaries.
- Overlay files are resolved once in `tpd_project::Project` into a `FileTable`; every later
  stage addresses a file by `FileId` and a location by `FileSpan` instead of cloning paths.
- Text is borrowed (`&str`) or stored as `Name` when it must outlive the source buffer.
  Clones exist only for semantic copies (collected facts, cache entries, generated files).
- Errors are typed enums with `thiserror`; no stage communicates failures through sentinel
  values.
- Diagnostics are values, not strings: `tpd_diag::Diagnostic` carries a typed `Code`, a
  `DiagnosticSite` (`FileSpan` for project files, a named span for standalone sources) and
  `DiagnosticData` with the repair (suggested replacement, missing localisation key). The
  CLI renders and fixes from those fields and never parses a message.

## Boundaries and registries

Traits mark extension points: `Extractor` (content index), `Check` (diagnostics),
`Generator` (codegen), `Command` (CLI), `FileReader` (byte input) and the hir/format
visitors. Registries are explicit
lists (`checks::registry`, `codegen::generators`, CLI dispatch), so adding a check or
generator is a local change rather than another flag threaded through the driver.

## Determinism

Tables, reports and digests are deterministic: schema generation follows CWTools config
order and stages its passes; diagnostics sort by file handle (assigned in path order) or
standalone label, then byte start, then code; JSON summaries
hash canonical serialisation. Never iterate a `HashMap` to produce output; use sorted keys
and explicit ordering. `generated/schema.summary.json` and
`generated/jump_table.summary.json` are CI contracts.

## Caches

The CLI caches are layered and content addressed (`schema`, `index`, `build` under
`.typepdx/cache/`). Keys combine the tool version, cache format version, schema digest,
project fingerprint (sorted path/length/modification-time, no file contents) and command
options, so unrelated edits do not invalidate unrelated work. `check` is not cached: it
depends on the whole resolution and the session recomputes it from at most two parses per
file. See [cli.md](../reference/cli.md#caches).
