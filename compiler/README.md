# TypePDX compiler crates

`compiler/` contains the TypePDX crates. The repository root is the Cargo workspace; this
directory only groups the crates. See `../AGENTS.md` for engineering rules and
`../docs/internals/architecture.md` for the dependency graph.

| Crate | Responsibility |
|---|---|
| `tpd_span` | source decoding, byte spans, line mapping, shared `Name` identifiers |
| `tpd_diag` | diagnostic type, severity and sink shared by all stages |
| `tpd_syntax` | lossless lexer/parser for PDX and CWT, CST/AST, verbatim printer, formatter |
| `tpd_config` | CWTools config model and generated schema tables |
| `tpd_project` | game/mod discovery, overlay resolution and world guard algebra |
| `tpd_index` | content index: definitions, duplicates, localisation and gfx symbols |
| `tpd_hir` | typed HIR lowered with schema shapes, scopes and context |
| `tpd_resolve` | references, unknown calls, flags, focus graph, shape and cardinality facts |
| `tpd_check` | diagnostic registry, suppression, deny groups and strict policy |
| `tpd_analysis` | jump table, CFG, dataflow and focus reachability |
| `tpd_edit` | patch engine, document IR and code generators |
| `tpd_lang` | `.tpd` lexer, parser, compiler and renderers |
| `tpd_cli` | the `typepdx` binary, JSON reports and layered caches |

Tests live in each crate's `tests/` directory. Build the workspace with
`cargo test --workspace`; run the full gate with `cargo xtask ci`.
