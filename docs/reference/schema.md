# Schema

TypePDX derives its knowledge of the game's scripting interface from the pinned CWTools
configuration (`third_party/cwtools-hoi4-config/`, MIT) instead of hard-coded lists.
`tpd_config` turns that configuration into serialisable tables; indexing, HIR lowering,
resolution and checking all read those tables.

## Pipeline

```text
Config/**/*.cwt
  → tpd_config::cwt        parse into entries with annotations and generic rule bodies
  → tpd_config::schema     staged builder: base tables, modifiers, aliases, single-alias
                           expansion, type-fragment merging, statistics
  → Schema                 deterministic tables + BLAKE3 digest
```

The pinned revision comes from `third_party/cwtools.lock` (`repo`, `commit`,
`pinned_at`). Generation never reads files it was not given, so output is
machine-independent.

## Tables

| Table | Contents |
|---|---|
| `effects` | effect name → overloads (accepted scopes, argument shape, cardinality, severity, required DLC, docs, source location) |
| `triggers` | trigger name → overloads (same fields without output scope) |
| `modifiers` | modifier name → category, scopes and source location |
| `modifier_categories` | category name → supported scopes |
| `scopes` | scope kind → aliases and parent scopes |
| `types` | content type → extraction rule (path, name field, filters, uniqueness), definition body rule and subtypes |
| `enums` / `values` | static enum and value-set tables |
| `complex_enums` | dynamically sourced enums (`country_tags`, …) with their project path |
| `links` | loc/scope link definitions |
| `effect_wildcards` / `trigger_wildcards` | names that are always user-defined |

Rule fields carry their CWTools cardinality and severity annotation. Definition bodies come
from `type[...]` entries plus top-level fragments (`event = { … }`,
`focus_tree = { … focus = { … } }`); nested fragments are merged into the matching type, and
`subtype[...]` declarations carry their own `type_key_filter` and `push_scope`.

Current tables for the pinned config:

```text
111 files, 2245 entries
571 effects (821 overloads), 604 triggers (783 overloads)
765 modifiers (19 categories), 27 scopes, 229 types
123 enums, 6 value sets, 17 links
154 subtypes, 4261 cardinality annotations, 29 complex enums
```

## Digest and summaries

`Schema::summary()` serialises the tables to canonical JSON, hashes it with BLAKE3-256 and
returns counts plus the digest. `generated/schema.summary.json` is committed and verified by
`cargo xtask ci`; the current digest is
`7a50baa90566758355997928a9db87b3b8f1b92456945ac2398446c2fe3d5cb5`. Regenerate it with
`cargo xtask gen-schema` when generation changes.

The full schema JSON is written by `typepdx schema --out <FILE>`; it is not committed.

## CLI

```bash
typepdx schema --config third_party/cwtools-hoi4-config/Config \
               --lock third_party/cwtools.lock \
               [--out target/schema.json] [--summary target/schema.summary.json]
```

The command prints one line per table group, the pinned provenance and the digest. Schema
generation is cached by config-tree fingerprint, lock contents and tool version
(`schema-<hash>.json` under `.typepdx/cache/`); pass `--no-cache` to force regeneration.

## Known modelling limits

The generator consumes the parts of CWTools config that apply to script checking. Interface
layout rules (GUI definitions), `localisation_inline` placement and game-version-specific
branches are parsed only as far as rule shapes/cardinalities require; see
[limitations](../limitations.md).
