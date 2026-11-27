# Command-line interface

The `typepdx` binary is provided by `tpd_cli`. Every subcommand prints its own help.

```bash
typepdx --help
typepdx check --help
```

## Exit codes

| Code | Meaning |
|---|---|
| `0` | completed with no failing findings |
| `1` | completed but reported a failure: syntax errors (`parse`, `cwt`), round-trip mismatch (`verify`), errors remaining (`check`), compile errors (`build`), digest mismatch (`jump-table --verify`), files needing formatting (`format --check`), failed patches (`patch`), generated mismatches (`codegen --check`), missing effect (`cfg`) |
| `2` | could not run: invalid arguments, unreadable files, missing project/schema, invalid JSON spec, bad `--world` syntax, no `.tpd` file found |

Reports go to stdout; project warnings, compile diagnostics and runtime errors go to stderr
(`warning: …`, `error: …`, or `file:line:column: severity: message`). Set
`TYPEPDX_STATS=1` to print one `stats:` line to stderr with the run's parse/read counters
(index stage and resolution stage); it is a diagnostic aid, not part of the stable report
format.

## Project options

Commands that load a project accept:

| Option | Meaning |
|---|---|
| `--game <DIR>` | game root; auto-discovered when omitted |
| `--mod <DIR-OR-FILE>` | mod directory or `.mod` descriptor; repeatable, in load order |
| `--enabled` | also load mods enabled in `dlc_load.json` |
| `--schema <FILE>` | pre-generated schema JSON |
| `--config <DIR>` | CWTools `Config/` directory; generates the schema for this run |
| `--lock <FILE>` | CWTools pin file used with `--config` |
| `--no-cache` | ignore and do not write cache entries |

`index`, `resolve`, `check`, `worlds`, `jump-table`, `cfg`, `dataflow` and `build` need
`--schema` or `--config`; `reachability`, `patch` and `codegen` do not. The `schema` command
takes `--config` directly.

## Caches

Caches live in `.typepdx/cache/` (override with `TYPEPDX_CACHE_DIR`) and are content
addressed. Entries are JSON and named `<namespace>-<key>.json`:

| Namespace | Written by | Key |
|---|---|---|
| `schema` | any command generating from `--config` | cache version, tool version, CWTools config tree contents, lock file contents |
| `index` | index/resolve/check | cache version, tool version, schema digest, project fingerprint |
| `build` | `build` | cache version, tool version, schema digest, project fingerprint, `--world`/`--dlc`, source contents |

The project fingerprint is the sorted `path/length/modification-time` of every effective
file, so it is cheap to compute and does not read file contents. Per-source `build` hits
replay generated files and diagnostics for that source only; editing one file therefore
invalidates the entries whose keys include it. `check` reports are deliberately **not**
cached: a check depends on the whole resolution, and the single-parse session recomputes it
quickly enough that replaying a whole-project report would only hide work. Cache I/O is best
effort: unreadable or corrupt entries are ignored and rewritten. `--no-cache` disables reads
and writes for that invocation. `typepdx cache status` lists entries per namespace and
`typepdx cache clean` deletes them; both accept `--dir <DIR>` to inspect an explicit cache
directory.

## `version`

```bash
typepdx version
```

Prints `typepdx <version>`.

## `parse`

```bash
typepdx parse <FILES>... [--cwt] [--tree] [--tokens]
```

Parses files and prints syntax errors plus `<file>: <bytes> B, <CST items> CST items,
<n> syntax errors`. `--tree` prints the CST, `--tokens` the token stream. Exit 1 on syntax
errors.

## `verify`

```bash
typepdx verify <FILES>... [--cwt]
```

Parses and prints each file again, comparing the bytes. Prints `OK <file> (N bytes)` or
`FAIL <file>: first difference at byte N`. Exit 1 on mismatch; syntax errors are printed but
do not fail the command.

## `cwt`

```bash
typepdx cwt <FILES>... [--tree]
```

Parses CWTools config files, prints top-level entry counts by bracketed kind and errors.
Exit 1 on syntax errors.

## `schema`

```bash
typepdx schema --config <CONFIG> [--lock <LOCK>]
               [--out <FILE>] [--summary <FILE>] [--no-cache]
```

Generates tables, prints table counts, provenance and digest; `--out` writes schema JSON,
`--summary` the summary JSON.

## `index`

```bash
typepdx index --game "<HOI4>" [--mod <MOD>]... [--enabled]
              (--schema <FILE> | --config <DIR> [--lock <FILE>])
              [--out <FILE>] [--top <N>]
```

Builds the content index and prints definition counts per type (`--top 0` prints all).
Duplicate definitions are printed to stderr (first 10). JSON output contains `project`,
`schema` and `index` sections (`stats`, `counts`, `duplicates`).

## `resolve`

```bash
typepdx resolve <project options> [--out <FILE>] [--top <N>]
```

Prints resolution statistics, the most frequent unknown calls, scope violations and
reference kinds. JSON output adds a `resolve` object with `stats`, `unknown`,
`scope_violations`, `references`.

## `check`

```bash
typepdx check <project options> [--strict] [--strict-shapes] [--no-cache]
              [--allow <NAME>]... [--deny <CODE|GROUP>]...
              [--analysis dataflow] [--analysis dlc-gate] [--baseline <FILE>]
              [--scope mods|vanilla|all] [--out <FILE>] [--sarif <FILE>] [--limit <N>]
```

Runs indexing, resolution and every checker. Prints project/index/worlds/diagnostics
summary, per-code counts and diagnostics (`--limit 0` prints all). `--out` writes the JSON
report described in [diagnostics.md](diagnostics.md#json-report-check---out). Exit 1 when
errors remain.

- `--analysis dataflow` additionally runs the dataflow analysis (`TPD4001`/`TPD4002`);
  the same happens when `--deny` selects either code or the `dataflow` group.
- `--analysis dlc-gate` reports DLC-gated effects/triggers used without a nearby
  `has_dlc`/`has_any_dlc` guard (`TPD3009`); `--deny compat` enables the same.
- `--baseline <FILE>` reads a previous check report and reports only diagnostics that are
  not already present in it (matched by file, byte range and code); the summary prints how
  many existing diagnostics were ignored and the exit status reflects only the new ones.
- `--scope mods|vanilla|all` filters reporting by the providing layer; `vanilla` excludes
  `mod:` layers.
- `--sarif <FILE>` writes the same diagnostics as SARIF 2.1.0 (rules, results, artifact
  locations and 1-based regions); severity maps `error`/`warning`.

## `worlds`

```bash
typepdx worlds <project options> [--limit <N>]
```

Prints the number of dimensions (dynamic/static), configuration-space size, game rules with
default/options/required DLC and the static dimensions. Exit 0.

## `jump-table`

```bash
typepdx jump-table (--schema <FILE> | --config <DIR> [--lock <FILE>])
                   [--game "<HOI4>" [--mod <MOD>]... [--enabled]]
                   [--out <FILE>] [--summary-out <FILE>] [--verify <FILE>]
```

Builds the dispatch table over effects, triggers, content types, enums and value sets
(scripted effects/triggers when a project is given). Writes the table (default
`target/jump_table.json`) and optional summary; `--verify` compares the digest with a
committed summary and exits 1 on mismatch. Summary fields: `version`, `hash`, `total`,
`effects`, `triggers`, `scripted_effects`, `scripted_triggers`, `types`, `enums`,
`value_sets`, `collisions`.

## `cfg`

```bash
typepdx cfg --effect <NAME> <project options> [--format dot|json] [--out <FILE>]
```

Builds the CFG of a scripted effect from `common/scripted_effects/`. Prints Graphviz DOT
(default) or JSON graph; branch blocks carry their `limit` condition, random cases carry
their weight, and `--out` prints block/edge/unreachable counts after writing the graph. Exit
1 when the effect is absent.

## `dataflow`

```bash
typepdx dataflow <project options> [--limit <N>] [--out <FILE>]
```

Prints file/variable/read/write counts and `TPD4001`/`TPD4002` issues. `--out` writes the
`DataflowReport` JSON (`variables`, `event_targets`, `issues`, `files`; each use records
`name`, `op`, `temp`, `path`, `span`, `script`).

## `reachability`

```bash
typepdx reachability <project options> [--limit <N>] [--out <FILE>]
```

Parses `common/national_focus/` without a schema and prints tree/focus/root/reachable
counts and unreachable focuses. Reachability is structural (prerequisite edges); game-rule
and DLC guards are not applied to reachability. Shared focuses included by a tree
(`shared_focus = <id>`) count as roots together with the branch connected to them through
prerequisite and relative-position links, so focuses that depend on an included shared focus
are reachable; shared focuses themselves are not counted in `focus_count`, `roots` or
`reachable`. `--out` writes the reachability JSON (`trees`, `focus_count`, `roots`,
`reachable`, `unreachable` entries with `id`, `tree`, `prerequisites`, `path`, `span`).

## `format`

```bash
typepdx format <FILES>... [--check | --write] [--style tabs|2spaces|4spaces]
```

Prints canonical output unless `--write` rewrites files or `--check` reports
`would reformat <file>`. Syntax errors fail the command. Default style is tabs.

## `patch`

```bash
typepdx patch --spec <FILE.json> <project options>
              [--out <DIR>] [--dry-run] [--format] [--json-out <FILE>]
```

Applies a declarative spec to the overlay-resolved project and writes changed files under
`--out` (default `target/patched`); game and mod files are never modified. Spec:

```jsonc
{ "patches": [
  { "target": "common/ideas/*.txt",
    "path": ["ideas", "country", "GER_my_idea"],
    "id": null, "op": "merge",
    "value": "stability = 0.05", "description": "optional" } ] }
```

`op` is `merge`, `extend`, `replace` or `remove`. `path` addresses the statement by key
chain; `id` disambiguates repeated blocks by their `id = …` field. `--dry-run` reports
without writing; `--format` formats results; `--json-out` writes the report JSON. Exit 1 on
failed patches.

## `codegen`

```bash
typepdx codegen --spec <FILE.json> <project options>
                [--out <DIR>] [--check] [--only <NAME>]... [--json-out <FILE>]
```

Runs the generators selected by `--only` (`rules`, `on_actions`, `loc`, `gfx`, `state`;
default all). Writes under `--out` (default `target/generated`). `--check` compares with
files on disk and exits 1 on mismatch. Generator outputs:

| Generator | Path |
|---|---|
| `rules` | `common/game_rules/typepdx_generated.txt` |
| `on_actions` | `common/on_actions/typepdx_generated.txt` |
| `loc` | `localisation/english/typepdx_l_generated_l_english.yml` |
| `gfx` | `interface/typepdx_generated.gfx` |
| `state` | the resolved state file's project-relative path |

## `build`

```bash
typepdx build --src <PATH> <project options> [--out <DIR>]
              [--world <RULE=OPTION>]... [--dlc <NAME>]... [--check] [--no-cache]
```

Compiles `.tpd` sources (file or directory) to the overlay layout described in
[language.md](language.md#build-outputs). `--out` defaults to `target/tpd-build`. Prints
written files with their kind and the module names; compile diagnostics go to stderr. Exit 1
on compile errors or `--check` mismatches, 2 on parse failure/service errors.

## `explain`

```bash
typepdx explain <NAME> <schema options>
```

Prints the schema entry for a name and its provenance: for effects and triggers every
overload with accepted scopes, output scope, cardinality, severity, required DLC, source
location, argument shape and the first documentation line; for content types the extraction
rule, filter keys, definition-rule field count and subtypes; for enums, value sets, complex
enums and modifiers their values/paths/scopes. Names match case-insensitively. Exit 1 when
the name is not in the schema.

## `cache`

```bash
typepdx cache [--dir <DIR>] <status|clean>
```

`status` prints the cache directory, per-namespace entry counts and bytes plus totals.
`clean` deletes every `*.json` entry and prints how many were removed. `--dir` defaults to
`.typepdx/cache` (or `TYPEPDX_CACHE_DIR`). Other files in the directory are left alone.

## `callgraph`

```bash
typepdx callgraph <project options> [--dead-only] [--limit <N>] [--out <FILE>]
```

Builds the scripted effect/trigger call graph: nodes are indexed scripted definitions, edges
are calls found in lowered script (calls outside scripted definitions are entry roots), and
`$parameter$` calls are recorded as dynamic. A definition is dead when no root path reaches
it. Prints counts, nodes (unless `--dead-only`), dead names with their location and a warning
when dynamic calls exist (the dead list may then be incomplete). `--out` writes the JSON
report (`nodes`, `edges`, `roots`, `reachable`, `dead`, `dynamic_calls`, `files`).

## `fix`

```bash
typepdx fix <project options> [--only case|loc|suppress]... [--write] [--out <DIR>]
            [--json-out <FILE>] [--limit <N>]
```

Runs the checker and plans machine-applicable fixes:

- `case` corrects identifiers using the checker's case-mismatch suggestion;
- `loc` collects undefined English localisation keys and generates
  `localisation/english/typepdx_fixes_l_english.yml` with `key:0 "key"` entries;
- `suppress` inserts `# typepdx: allow-next(CODE)` before the offending line.

Nothing is modified unless `--write` is given; then edited files are written as overlay
copies under `--out` (default `target/fixed`). `--json-out` writes the planned edits,
generated keys and written files. Exit 0 when a plan was produced (even if empty output is
reported in the JSON); the preview lists counts and edits.

## `rename`

```bash
typepdx rename <focus|idea|event|character|technology|decision|flag|loc-key>
               <OLD> <NEW> <project options>
               [--write] [--out <DIR>] [--json-out <FILE>]
```

Plans a cross-project rename from the content index: definition sites are found through the
index (loc-key definitions include every indexed language file), references through
kind-specific statement shapes (focus, idea, event, character, technology, decision, flag
and localisation text/tooltip fields). It refuses to rename onto an existing definition
and counts occurrences in unrecognised contexts as skipped. The default is a dry-run
preview; `--write` emits modified overlay copies under `--out` (default `target/renamed`),
never touching game or mod files. `--json-out` writes the plan. Exit 1 when the target does
not exist, conflicts, or no occurrences were found.
