# CWTools parity and roadmap status

This page records which CWTools behaviours TypePDX implements and which are deliberately
skipped because they need mechanisms that are too complex or error-prone to be worth the
risk. It is a status page, not a promise list.

## Implemented

| Area | Behaviour |
|---|---|
| Lossless syntax | PDX/CWT CST round-trips every byte; UTF-8 with Latin-1 fallback; formatter |
| Schema | effects/triggers with scopes, shapes, cardinality, severity, required DLC, docs; modifiers; scopes; types with extraction rules; subtypes and nested rule fragments; enums; value sets; links; complex-enum sources; deterministic digest |
| Indexing | definitions per type (subtype key filters), duplicates, localisation keys, gfx sprites, layer attribution |
| Resolution | unknown calls, scope violations, nested-reference collection, shape facts, field cardinality facts, focus graph, flags, variant guards |
| Checker | `TPD1001`–`TPD1008`, `TPD2001`–`TPD2007`, `TPD3001`–`TPD3004`/`TPD3006`–`TPD3009`, suppressions, deny groups, strict modes; unknown fields, atom value types/ranges/value sets, random/AI numeric weights and opt-in DLC gating |
| Dataflow | `TPD4001`/`TPD4002` via `dataflow` command and opt-in `check --analysis dataflow` |
| Project | game discovery, DLC/integrated-DLC/mod layers, `replace_path`, dependency-ordered mods, world dimensions, warnings |
| Localisation | structured `.yml` parsing (encoding-aware, header/path language detection), multi-language key index, English-missing (`TPD2006`) and per-language coverage (`TPD2007`) diagnostics |
| Editing | merge/extend/replace/remove patches; game rules/on_actions/loc/gfx/state generators |
| `.tpd` | declarations, runtime variants, slices, typed references, copies, extends, renderers, compile diagnostics, per-source build cache |
| CLI/CI | JSON reports, SARIF 2.1.0, layered caches with `cache status|clean`, `--baseline`, `--scope`, `explain`, digest checks in `cargo xtask ci` |
| Call graph | scripted effect/trigger graph with entry roots, `$` dynamic calls, transitive dead-code command (`callgraph`); `TPD3006` uses the same graph for mod-layer dead code |
| Refactoring | `rename` preview/overlay apply for focus/idea/event/character/technology/decision/flag/localisation keys with conflict and skipped reporting |
| Quick fixes | `fix` plans case corrections, missing-English-localisation generation and suppression insertion; dry-run by default, overlay output |
| CFG | branch conditions, random weights, deterministic block ids, unreachable-block detection |

## Deliberately out of scope

These are the boundaries stated in [limitations.md](limitations.md); they require runtime
state, engine internals or non-script resource formats rather than more static checking.

| Area | Reason |
|---|---|
| `.gui` / `.asset` / `.csv` and texture resources | format-specific resource layers; the generic CST keeps them lossless but they are not semantically modelled |
| OOB/UI-only references and other engine tables | not described by script rules; rename reports such occurrences as skipped instead of guessing |
| Runtime flag/variable/event-target values; flow-insensitive dataflow ordering | requires running the engine; `TPD4001`/`TPD4002` stay best-effort static warnings |
| Focus reachability under game-rule/DLC guards | world conditions are modelled for `TPD3001`, not for structural reachability |
| Launcher playsets/worksets and DLC-enablement resolution | launcher state lives outside descriptors; dependency declarations are honoured |
| Engine per-file load order beyond directory `replace_path` | engine internals |
| Engine-invoked scripted callables not reachable from script | registration is engine-side; `callgraph` roots are script calls |
| `TPD1004` default-on | shape rules still have config-driven false positives; intentionally opt-in via `--strict-shapes` |

The reference pages describe the implemented semantics (scope inference, type checks,
localisation coverage, call graphs, CFG, rename/fix behaviour).

