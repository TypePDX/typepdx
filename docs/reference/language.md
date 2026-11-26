# TypePDX language (`.tpd`)

TypePDX source is a typed, declarative layer over PDX script. A `.tpd` file declares content
(`focus_tree`, `idea`, `game_rule`, …), patches existing definitions (`extend`), selects
content per configuration (`variant`, `slice`) and references content by type
(`@focus(...)`). `typepdx build` compiles it into ordinary PDX files plus overlay patches.

Raw PDX inside typed bodies is preserved and re-indented on emission, so a `.tpd` file can
host arbitrary game content while adding typing, variants and patches.

## Source form

```text
module my_mod              # optional; used in file names, default typepdx_generated

focus_tree my_tree {
    icon = GFX_goal_tree   # tree-level PDX fields are copied as-is
    focus my_focus {       # focus children are typed and get their id generated
        icon = GFX_goal
        x = 0
        y = 0
    }
}
```

`//` comments are accepted and emitted as `#`. File extensions are `.tpd`; `build --src`
accepts a file or a directory and compiles every `.tpd` file in sorted order.

## Declarations

| Declaration | Syntax | Output |
|---|---|---|
| focus tree | `focus_tree <id> { <tree fields>; focus <id> { <body> } }` | `common/national_focus/<module>_tpd.txt` |
| idea | `idea <id> [in <category>] { <body> }` | `common/ideas/<module>_tpd.txt` (grouped by `in`, default `country`) |
| event | `<kind>_event <id> { <body> }` | `events/<module>_tpd.txt` with `add_namespace` for each dotted prefix |
| extend | `extend <kind> <target> { merge {…} replace {…} remove { keys } }` | overlay copy of the target's file |
| variant | `variant <name> [on <hook>] { when <guards> { items } else { items } }` | items + `common/on_actions/<module>_tpd.txt` selector |
| slice | `slice <name> { when <guards> { items } [else { items }] }` | only the matching case |
| game rule | `game_rule <id> { default = <option> option <name> [ { <body> } ] }` | `common/game_rules/<module>_tpd.txt` |
| copy | `copy <name> { <pdx> }` | not emitted; reusable body |
| loc | `loc <language> { <key> = "text" }` | `localisation/<language>/<module>_tpd_l_<language>.yml` |
| gfx | `gfx <sprite> { <body> }` | `interface/<module>_tpd.gfx` |
| character | `character <id> { <body> }` | `common/characters/<module>_tpd.txt` |
| country history | `country_history <TAG> { <body> }` | `history/countries/<TAG> - <module>_tpd.txt` |
| technology | `technology <id> in <folder> { <body> }` | `common/technologies/<module>_tpd.txt` |
| decision category | `decision_category <id> { <body> }` | `common/decisions/categories/<module>_tpd.txt` |
| decision | `decision <id> in <category> { <body> }` | `common/decisions/<module>_tpd.txt` |

Declarations inside a `variant` or `slice` case are compiled like top-level declarations.
Runtime variant cases emit every case and generate an `on_actions` selector guarded by the
declared game rules; `slice` cases are evaluated at build time from `--world`/`--dlc` and
only the first matching `when` (or the `else` fallback) is emitted.

## Extend

`extend` patches fields of a definition already present in the project:

- `merge { … }` adds fields that do not exist yet;
- `replace { … }` replaces existing fields or adds missing ones;
- `remove { key key … }` deletes fields.

The output is an overlay file at the target's project-relative path, so the mod overrides the
original. Extend targets are resolved through the content index; a missing target is a
compile diagnostic (exit code 1), not a panic.

## Variants and slices

```text
variant trees on on_startup {
    when game_rule("GER_focus_tree") = "A" and has_dlc("Man the Guns") { … }
    else { … }
}
slice trees {
    when game_rule("GER_focus_tree") = "A" { … }
    when has_dlc("Man the Guns") { … }
    else { … }
}
```

`game_rule(...)` guards require the rule to be declared in the source or the project; a
slice guard without a `--world RULE=OPTION` assignment is a compile error. `has_dlc(...)`
matches `--dlc` names exactly.

## Typed references and copies

Inside raw bodies:

- `@copy(name)` inserts a copy body (copies may nest; cycles and unknown names are errors);
- `@focus(target)`, `@focus_tree`, `@idea`, `@event`, `@character`, `@technology`,
  `@decision`, `@state`, `@dynamic_modifier`, `@game_rule`, `@country_tag`, `@gfx` are
  checked against the project index, the source's own declarations and the localisation/gfx
  symbol tables, then rewritten to the plain target name.

Targets containing `$`, `@` or `[` are left untouched (dynamic references). Unknown copies
report `TPDL130`; unknown typed references report `TPDL131` with a nearest-name suggestion.

## Compile-time diagnostics

| Code | Meaning |
|---|---|
| `TPDL104` | duplicate localisation key for one language |
| `TPDL107` | event body `id` differs from the declared id |
| `TPDL110` | numeric field is not a number |
| `TPDL111` | missing recommended field (icon, picture, title, start year, …) |
| `TPDL112` | value shape looks wrong (icon not a GFX name, duplicate `name` field, …) |
| `TPDL113` | unknown focus reference (`relative_position_id`, prerequisite) |
| `TPDL114` | malformed `prerequisite` |
| `TPDL115` | field that must be a block is an atom |
| `TPDL120` | typed body is not valid PDX |
| `TPDL130` | unknown copy (or copy cycle) |
| `TPDL131` | unknown typed reference |

Uncoded errors cover the remaining semantic problems (duplicate declarations, collisions
with project definitions, invalid country tags/language names, undeclared game rules for
selectors, bad `--world` syntax). Build exits 1 on any compile error, 2 when parsing fails or
no `.tpd` file is found.

## Build outputs and caches

`typepdx build` writes files under `--out` (default `target/tpd-build`) mirroring the mod
overlay layout, prints the module names and writes `descriptor.mod`. `--check` compares
generated content with the files on disk and exits 1 on mismatch.

Compilation is cached per source file: the key hashes the source contents, schema digest,
project fingerprint, `--world`/`--dlc` options and tool version. Editing one `.tpd` file only
recompiles that file; `--no-cache` bypasses reads and writes.
