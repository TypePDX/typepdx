# Diagnostics

TypePDX reports problems with stable codes. Codes are part of the CLI contract: suppression
comments, `--deny` arguments and JSON reports refer to them.

## Severity and exit status

Diagnostics are warnings or errors. `typepdx check` exits 1 when at least one error remains,
0 otherwise. `--strict` promotes every warning to an error; `--deny <CODE|GROUP>` promotes
selected codes or groups before that decision. `--strict-shapes` enables shape checks
(`TPD1004`).

## Codes

### Calls, scopes and schema rules

| Code | Meaning |
|---|---|
| `TPD1001` | unknown effect name in an effect context |
| `TPD1002` | unknown trigger name in a trigger context |
| `TPD1003` | call used in a scope no overload accepts (up to four accepted scopes shown); literal scope names push their schema scope, `this` keeps the current scope, `prev`/`prevprev`/… resolve to enclosing scopes (unknown past the file root), `from` uses the enclosing scope (unknown at the file root), `root` resolves to the file root scope (unknown unless the caller supplies one), iterator triggers (`any_owned_state`, ...) push their declared single `push_scope`, `mio:`/`sp:` links open their declared output scope, and a collection's `operators.limit` runs in the scope of the collection input (`input = game:all_states` → state). The check follows the config's `is_subscope_of` chain (a character block satisfies country scope) and treats aliases of one scope as the same scope (`project`/`special_project`) |
| `TPD1004` | effect/trigger argument shape mismatch (atom vs block vs missing); off by default, enable with `--strict-shapes` |
| `TPD1005` | field occurrence count outside the schema cardinality, for call argument blocks and content definition bodies |
| `TPD1006` | field not declared by any accepted schema rule for the block |
| `TPD1007` | atom value has the wrong type, numeric range or value-set membership (`int`, `float`, `bool`, `percentage`, `date`, `value_set[...]`) |
| `TPD1008` | random-list weight or `ai_will_do`/`ai_chance` `factor` is not numeric |

`TPD1001`/`TPD1002` suggestions prefer case-mismatched project symbols, then the nearest
schema name. Names accepted with `--allow` are skipped. `common/aces/` effect blocks accept
schema modifier names.

A block key can be both an effect call and a definition-shaped record: `ai_strategy` inside
a plan and `add_trait` inside a military industrial organization are declared as block fields
by their content type's rule even though an unrelated effect shares the name. Value and
unknown-field checks therefore also try the type-rule shapes for such keys, so the record's
fields are validated against the definition rule instead of being reported as unknown call
arguments. `TPD1005` aggregates occurrences per name/field/min/max and names the
number of violating blocks. CWTools scope annotations are applied where lowering knows the
field's rule: `## push_scope` changes the scope of the annotated field's block (an open `any`
scope suppresses reports inside it), and `## replace_scope` rebinds `this`/`root`/`from`/
`fromfrom` on the scope chain (the chain carries the bindings into nested blocks). A
definition body's annotations come from its content type plus the subtypes its body matches
(a subtype applies when the body uses one of its declared keys and no `## only_if_not`
sibling matched), so a state-targeted decision's `target_trigger` gets its own
`this`/`from` bindings instead of the country-targeted variant's. The type rule also gives
its fields their context (`completion_reward` and joint rewards run effects, `available`
runs triggers), so iterators inside those blocks push scopes as usual. Definition bodies
also keep their data references in effect blocks (a reward's `custom_effect_tooltip` is a
localisation key). Localisation-command payloads
(`tooltip = { STATE = [447.GetName] }`) are data, and a dynamic scope prefix (`var:`, `temp_var:`,
`scope:`) opens an unknown scope instead of inheriting the statically enclosing one. See
[schema.md](schema.md#field-scope-annotations).

### References and definitions

| Code | Meaning |
|---|---|
| `TPD2001` | undefined nominal reference: content types, numeric state ids, enum and complex-enum values |
| `TPD2002` | duplicate definition for a unique type (focus, idea, event, character, scripted effect/trigger, …) |
| `TPD2003` | undefined localisation key (references are validated against English keys; keys that exist only in other languages are `TPD2006`) |
| `TPD2006` | localisation key exists in non-English languages but not in English |
| `TPD2007` | a non-English language present in the project is missing keys that English defines (one aggregated diagnostic per language) |
| `TPD2004` | undefined GFX sprite (`GFX_` names; `_small` variants resolve to their base sprite) |
| `TPD2005` | event namespace problem: id without a dot, or a namespace no `add_namespace` declares |

Nominal references are validated against the trusted content types
(`focus`, `shared_focus`, `event`, `idea`, `character`, `state`, `decision`,
`dynamic_modifier`, `technology`, `country_tag_file`, `oob`, `building`, `game_rule`, …).
References are deduplicated with an occurrence count. Focus references stay separate per
guard because variant-guard checking compares each reference's world condition; every other
kind aggregates by kind and target, so the same undefined target referenced under different
guards is one row with a combined count. Case-only
mismatches add a `did you mean` suffix. Dynamic targets (`var:`, `event_target:`, `$`, `@`,
`^` array indices, `scope[...]`, dotted `TAG.variable` scope expressions) are skipped; event
ids (`namespace.number`) and localisation keys are the dotted forms that stay checkable, and
a state position only checks numeric state ids, so a bare identifier there is treated as a
run-time variable or event target. A target referenced through several kinds is treated as
ambiguous and skipped. `enum[dlc]` and enums whose values contain `TODO` placeholders are
open; a static enum also accepts names the project defines as content symbols (mods extend
the pinned config's lists with new equipment archetypes, roles, ...), and only names nothing
defines are reported. Complex enums are validated against the values extracted from the
files each CWTools declaration selects (`path` plus optional `path_file`/`path_extension`, located with the
declaration's `name` rule), unioned across repeated declarations of one enum name. The old
directory-to-content-type guess is used only when no values could be extracted, and enum
positions treat dotted/`constant:` scope expressions as dynamic targets.

`TPD3007`/`TPD3008` correlate flag names case-insensitively and read both value forms
(`set_country_flag = X` and `set_country_flag = { flag = X ... }`, likewise state, global,
character and unit-leader flags); diagnostics keep the spelling used at the site. Weight
checks (`TPD1008`) accept numeric literals and run-time weight expressions: `@constant`,
`var:`/`event_target:` forms, bare saved-variable names (`random_list = { chance = { … } }` is
vanilla style) and arithmetic/scope expressions; only malformed weight keys are reported.
Atom value rules generally skip run-time values (`@constant`, `var:`/`temp_var:`/
`event_target:`, `TAG.variable` scope chains, `^` array indices, `$param$`), because their
type or enum membership cannot be checked statically; `values = { value[variable] }` and
`value[array]` are treated as open expression types rather than closed value sets. Integer
rules accept fractional numeric literals (the engine truncates them and vanilla content
relies on it). Complex enums whose extracted values are country tags are matched
case-insensitively (the tag shape accepts mod tags that mix uppercase letters and digits,
such as `D01`) and also accept run-time scope expressions in tag positions; other complex
enums are matched exactly and a literal three-letter tag that does not exist is still
reported. A literal atom declared beside an enum rule for the same key (`phase = no` next to
`phase = enum[phases]`) is treated as a keyword alternative, not an enum value.


### Focus graphs, dead code and flags

| Code | Meaning |
|---|---|
| `TPD3001` | reference reachable in a world where the target's variant guard is not implied |
| `TPD3002` | focus prerequisite cycle |
| `TPD3003` | focus unreachable from any focus without prerequisites |
| `TPD3004` | prerequisite crosses focus trees |
| `TPD3006` | scripted effect/trigger transitively unreachable from any call outside scripted definitions (mod layers only) |
| `TPD3007` | flag set in a mod but never checked |
| `TPD3008` | flag checked in a mod but never set |
| `TPD3009` | DLC-gated effect/trigger called without a `has_dlc`/`has_any_dlc` guard nearby; enabled by `check --analysis dlc-gate` or `--deny compat` |

`TPD3001` compares the world condition under which the target definition is available (for
example focus trees selected by a game-rule option) with the condition at the reference;
game-rule names and options compare case-insensitively. The reference condition is derived
from the resolver's guard flow, not just from `if` limits: trigger blocks are evaluated in
order, so earlier statements guard later ones, an `OR` alternative is only reached when the
earlier alternatives were false, a definition's `available`/`visible`/`allowed`/`possible`/
`trigger` blocks guard its body, and `has_focus_tree = T` implies the world condition under
which `T` is loaded. Layers provided by the base game are not reported for
`TPD3006`/`TPD3007`/`TPD3008`.

### Dataflow

| Code | Meaning |
|---|---|
| `TPD4001` | temporary variable read but never written |
| `TPD4002` | event target read but never saved |

Dataflow is path-insensitive and conservative. It is reported by `typepdx dataflow`
directly, and inside `typepdx check` when `--analysis dataflow` is given or `--deny`
selects one of the codes or the `dataflow` group.

### `.tpd` compile codes

`TPDL104`, `TPDL107`, `TPDL110`–`TPDL115`, `TPDL120`, `TPDL130`, `TPDL131` are described in
[language.md](language.md#compile-time-diagnostics).

## Suppression comments

Inside a script file, diagnostics can be suppressed with comments (the prefix also works as
`// typepdx:`):

```text
# typepdx: allow(TPD2001)             — whole file
# typepdx: allow-next(TPD1001)        — next non-blank, non-comment line
some_effect = yes # typepdx: ignore(TPD1001)   — same line
```

Codes are comma- or space-separated. Suppressions are applied before `--deny`/`--strict`
promotion.

## Deny groups

| Group | Codes |
|---|---|
| `calls` | `TPD1001`, `TPD1002`, `TPD1003`, `TPD1004`, `TPD1005` |
| `refs` | `TPD2001`, `TPD2003`, `TPD2004`, `TPD2005`, `TPD2006`, `TPD2007` |
| `duplicates` | `TPD2002` |
| `schema` | `TPD1006`, `TPD1007`, `TPD1008` |
| `dataflow` | `TPD4001`, `TPD4002` |
| `dead-code` | `TPD3002`, `TPD3003`, `TPD3004`, `TPD3006`, `TPD3007`, `TPD3008` |
| `variants` | `TPD3001` |
| `compat` | `TPD3009` |
| `all` | every code above |

Unknown group/code names are usage errors (exit code 2).

## Text output

`typepdx check` prints a project/index/worlds/diagnostics summary, per-code counts, then one
line per diagnostic:

```text
file:line:column: severity[CODE]: message
```

Paths are project-relative with forward slashes; lines and byte columns are 1-based. The
report is sorted by file, byte start and code, so repeated runs are identical. `--limit N`
truncates the printed list (`0` prints all) without affecting `--out`.

## JSON report (`check --out`)

```jsonc
{
  "project": { "game_version": "...", "enabled_mods": [], "disabled_dlcs": [], "warnings": [], "layers": [] },
  "schema": { "commit": "...", "pinned_at": "...", "digest": "...", "types": 229 },
  "worlds": { "dimensions": 0, "dynamic": 0, "configurations": "0" },
  "stats": {
    "index": { "files_parsed": 0, "files_with_syntax_errors": 0, "definitions": 0,
               "types_with_definitions": 0, "duplicates": 0 },
    "resolve": { "files_parsed": 0, "effect_calls": 0, "trigger_calls": 0, "scripted_calls": 0,
                 "unknown_calls": 0, "references": 0, "scope_violations": 0 },
    "check": { "errors": 0, "warnings": 0, "by_code": { "TPD1001": 0 } }
  },
  "diagnostics": [
    { "file": "common/scripted_effects/x.txt", "line": 10, "column": 3, "start": 123,
      "end": 140, "layer": "game 1.20.0.0", "code": "TPD1001", "severity": "warning",
      "message": "unknown effect `...`" }
  ]
}
```

Cached check output replays byte-identical text and JSON; see [cli.md](cli.md#caches).


