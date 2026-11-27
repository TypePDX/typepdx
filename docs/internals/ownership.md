# Ownership model

TypePDX is a batch compiler for a whole game installation. A run has exactly one owner:
`tpd_session` hands stage products forward by value, and later stages borrow them. The model
follows the parts of rustc's architecture that transfer to a single-threaded batch tool and
records where it deliberately differs.

## One owner per run

The pipeline is encoded in the type system by `tpd_session`:

```text
Session ──index──▶ IndexedSession ──resolve──▶ ResolvedSession
```

- `Session` owns the loaded `Project` and generated `Schema`.
- `IndexedSession` owns the content index. Indexing reads and parses every indexed file once
  and hands the same tree to each matching extractor.
- `ResolvedSession` owns the resolution facts, the scripted call graph, optional dataflow
  facts and the world configuration space. Resolution parses every script file once, reuses
  those trees for both walker passes and for the call-graph/dataflow scan, then drops them.
- Later stages borrow `&ResolvedSession` (or `&IndexedSession`); they do not re-read project
  files and do not keep a second copy of the schema.

`TYPEPDX_STATS=1` prints the counters; `tpd_session/tests/session.rs` asserts them with an
injected `CountingReader`.

## Handles instead of copied paths

`tpd_project::FileTable` assigns a `FileId` to every effective file in project-relative path
order. A location is a `FileSpan { file: FileId, span: Span }`. Collected facts (references,
unknown calls, scope/cardinality/shape violations, flags, focus nodes, diagnostics, analysis
reports) carry handles; the path and layer label are resolved through the file table only
when a report is rendered.

`FileSpan` is not part of any JSON report. It does derive serde for content-addressed caches
whose key pins the whole file table, so handle assignment is reproducible for that entry.

## Staged data instead of lazy queries

rustc's query system memoizes per-item computations behind a `TyCtxt`. TypePDX uses an eager
fixed pipeline instead: a command declares which stages it needs, the session runs them in
order, and each stage product becomes part of the next owner. This is simpler (no interior
mutability, no cycle detection, no unsafe arena allocation), matches a batch CLI, and removes
repeated work without a query engine. `Lowerer::lower_source` is the only on-demand
operation, for commands such as `cfg` that need one file's HIR after the session is built.

## Schema and HIR representation

The generated schema keeps its serialized form as the deterministic JSON contract.
`Schema::index()` derives a cached `SchemaIndex` with `ScopeId`/`ScopeSet` bitsets, classified
`AtomRule`s and a `WellKnown` table of structural entry names. The cache is skipped by serde,
ignored by equality and never part of the digest. The resolver decides effect/trigger scope
compatibility with the bitsets (falling back to string comparison for hand-built schemas
whose scope tokens have no id), classifies argument references through `AtomRule`, and the
checker resolves trusted and special content-type names through `WellKnown`.

`Lowerer` writes one flat `HirArena` per file. Statements, anonymous blocks and bare atoms
are arena nodes addressed by Copy `HirId`s; blocks store child handles and every node stores
its parent handle, so ancestor rules (`has_dlc` guards, `focus_context`) need no syntax walk.
Lowering captures the data later passes need exactly once: statement/block/atom spans, the
typed operator, the cleaned atom with its quoted flag and whether the node sits in a
`focus`/`shared_focus` definition. Effect blocks and iterator triggers also push the schema's
declared output scope (`## push_scope`), so nested statements carry the scope they actually
run in; an immutable `ScopeChain` records the enclosing scopes so `prev`/`prevprev`/… can walk
back out and `root` resolves to the file's root scope (unknown unless the caller supplies one
through `Lowerer::with_root_scope`). The chain also carries the `## replace_scope` bindings
(`this`/`root`/`from`/`fromfrom`) so nested blocks resolve those keywords against the annotated
values. `tpd_resolve`, `tpd_analysis` and the `cfg` command walk
the arena with `HirId`s, and no HIR type retains a `rowan::SyntaxNode`; only `lower_source`
borrows the syntax tree, and it drops it on return.

## Boundary copies

Copies are allowed only at a boundary, where a consumer needs owned data anyway:

- rendered reports and JSON/SARIF documents (path strings, line numbers, code labels);
- generated files and `.tpd` build outputs;
- cache entries, which must be self-contained;
- editing plans (`RenameEdit`, `PatchAction`), whose domain is paths rather than handles.

Inside the pipeline a `clone()` of a path, layer, parse tree, rule shape or clause is a smell.
`tpd_session`'s stage-scoped parse reuse is the one intentional temporary buffer: it is
dropped before the `ResolvedSession` is returned.

## Relationship to rustc

| rustc | TypePDX | Why |
|---|---|---|
| `SourceMap` owns all source files and spans are global offsets | `FileTable` owns file entries; `Span` stays file-local | PDX files are independent; no cross-file span arithmetic is needed |
| `HirId`/`DefId` are Copy typed indices into arenas | `FileId`/`FileSpan`/`ShapeId`/`TypeId`/`HirId` handles | Same ownership benefit without `'tcx` lifetimes |
| `IndexVec<I: Idx, T>` | `Vec<T>` + `newtype(u32)` and `Range<u32>` child pools | No new dependency or macro machinery |
| `TyCtxt<'tcx>` single context | `&Session` / `&ResolvedSession` | Lifetime stays at the call site; no `'db` on every type |
| Global interned `Symbol(u32)` | `Name` stays `Arc<str>` | No global mutable interner or leaked strings. Identifier clones are pointer copies; typed IDs and enums are used where strings were merely keys. |
| `bumpalo`/arena `&'tcx` allocation | `Vec` + indices | `forbid(unsafe_code)` and KISS; same ownership semantics |
