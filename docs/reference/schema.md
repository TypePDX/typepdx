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
| `enum_literals` | literal keyword alternatives declared beside an enum rule for the same key (`phase = enum[phases]` and `phase = no`), consulted before treating an atom as an enum value |
| `complex_enums` | dynamically sourced enums (`country_tags`, …): every CWTools declaration of the name keeps its project path, optional `path_file`/`path_extension` and its value-locating `name` rule |
| `links` | loc/scope link definitions |
| `effect_wildcards` / `trigger_wildcards` | names that are always user-defined |

Rule fields carry their CWTools cardinality and severity annotation. Definition bodies come
from `type[...]` entries plus top-level fragments (`event = { … }`,
`focus_tree = { … focus = { … } }`). Three CWTools constructs need more than a literal field
list, and the generator/checker understand them:

- **Alternative declarations.** The config may declare one key several times to describe
  alternatives (`icon = <spriteType>` and `icon = { … }`, `gender = male/female/undefined`,
  `swap_ideas`' `add_idea: <idea>` and `add_idea: value[variable]`). A value is accepted when
  any declaration accepts it, and cardinality is aggregated per key: required only when every
  alternative requires it, unbounded when any alternative is unbounded.
- **Wildcard keys.** `scalar`, `int`, `<type>`, `alias_name[...]`, `enum[...]`, `value[...]`
  and bracketed variants name patterns rather than literal fields (`tpd_config::is_wildcard_key`
  / `wildcard_key_matches`); they accept matching script keys (`scalar` any key, `int` integer
  keys) and keep their value shape. This is what makes idea bodies, `check_variable` variable
  names and numbered division/ship-name entries validate instead of producing unknown-field
  noise.
- **Fragments and subtypes.** Nested fragments are merged into the matching type; fields
  contributed by a fragment are treated as optional because the config repeats keys to spell
  alternative bodies (the two `focus = { … }` fragments in `focus_tree`). Subtype rules are
  cumulative optional role fragments: definition bodies accept the union of all subtype
  fields, nested requiredness is enforced only for the type's own rule. Types located through
  `skip_root_key` (`idea` inside `ideas`) derive their body rule from the wildcard entry of
  the configured path (the `scalar = { … }` fragment in `ideas.cwt`).
- **Alias-shaped and prefixed fragments.** A type may be declared as an alias reference
  (`sp_prototype_reward = single_alias_right[sp_proto_reward]`) and a fragment block may use a
  prefixed spelling (`style = { … }` describes `focus_style`); the generator expands the alias
  body and matches such blocks to the unique type whose name ends with `_<key>`.
- **Per-file types.** `type_per_file = yes` types that CWTools names after the file (`oob`:
  `history/units/AFA_1936.txt` is the `AFA_1936` OOB) are extracted once per file from the
  file stem; structural blocks inside the file (`division_template`, `units`, …) are not
  definitions and the file has no statement body to field-check.
- **Merged nested cardinalities.** Nested block rules from several alternatives are merged;
  a field required by only one alternative stays optional in the merged view, so nested
  requiredness is enforced only for fields every alternative declares.
- **Field scope annotations.** `## push_scope` and `## replace_scope` on a rule field are kept
  in the schema as a `FieldScope` (`push` plus `this`/`root`/`from`/`fromfrom`
  replacements). HIR lowering applies `push_scope` to the field's block (an open `any` scope
  leaves its contents unchecked) and carries the `replace_scope` bindings on the scope chain,
  where `this` replaces the current scope and `root`/`from`/`fromfrom` override the matching
  keywords for nested blocks. That models the CWTools semantics (`ReplaceScopes`). A
  definition body's bindings come from the content type's rule plus the subtypes the body
  matches: a `TypeSubtype` now keeps its `## only_if_not` siblings, and the resolver matches
  subtypes by the definition body keys they declare, so country- and state-targeted decision
  entries keep their own annotations instead of merging. The type rule also classifies each
  definition field's block as effect or trigger text, so both kinds apply their annotations
  and their iterators push scopes normally.
- **Scope hierarchy and aliases.** `ScopeDef::is_subscope_of` is part of the schema digest; the
  derived `SchemaIndex` closes the hierarchy transitively (`character` is a sub-scope of
  `country`, so country calls are valid in a character block) and maps every alias spelling to
  one scope id (`project`/`special_project`).
- **Types without fields.** When the pinned config declares a type path but no body rule at
  all (for example `script_constant`), the type carries no field contract and field-level
  checks are skipped instead of reporting every field.

- **Complex enums.** Values are extracted from the project with the configured `name` rule:
  bare `enum_name` items capture bare atoms (strategic-region province lists, continent
  names), `enum_name = scalar`/`enum_name = {}` capture statement keys, and a field whose
  value shape is `enum_name` captures the value (country tags, idea tokens). When the config
  declares the same enum name more than once, the extracted sets are unioned.

Current tables for the pinned config:

```text
111 files, 2245 entries
571 effects (821 overloads), 604 triggers (783 overloads)
765 modifiers (19 categories), 27 scopes, 229 types
123 enums, 6 value sets, 17 links, 4383 cardinality annotations
154 subtypes, 4698 cardinality annotations, 29 complex enums
```

## Digest and summaries

`Schema::summary()` serialises the tables to canonical JSON, hashes it with BLAKE3-256 and
returns counts plus the digest. `generated/schema.summary.json` is committed and verified by
`cargo xtask ci`; the current digest is
`6aac948c6b50e70bfa2c282704f61607055aa791a42c20382117e4afd45ce4a7`. Regenerate it with
`cargo xtask gen-schema` when generation changes. CWT sources are parsed with CRLF line
endings normalized to LF, so entry spans and therefore the digest do not depend on the
checkout's line-ending configuration.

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


