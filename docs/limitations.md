# Scope boundaries

TypePDX is a static tool. This page lists what is intentionally out of scope; everything
described in [reference](reference/) is implemented. Analysis semantics that are heuristic
but implemented (for example scope inference or flow-insensitive dataflow) are documented on
their reference pages instead of being repeated here as "cannot".

## Out of scope: GUI and non-script resources

- Interface layouts (`.gui`) and non-script resource formats (`.asset`, `.csv`, texture
  metadata, sound banks) are parsed losslessly as text where they are read at all, but not
  semantically modelled. Rules that live only in those layers are not checked.
- Texture/image file existence is not resolved; GFX checks validate sprite names from
  `.gfx` files, not texture paths on disk.
- Engine tables that are not script rules (OOB ordering, UI-only references, launcher
  metadata beyond descriptors) are outside the schema.

## Out of scope: full engine/game simulation

TypePDX never runs the game. Behaviour that requires runtime state or engine internals is
out of scope:

- Runtime values of flags, variables, event targets and dynamic references; these are
  skipped or handled by name-level analyses (`TPD4001`/`TPD4002` are flow-insensitive,
  best-effort warnings).
- Focus reachability under game-rule/DLC world guards: reachability is structural from
  prerequisite roots. World conditions are modelled for definition-guard checks
  (`TPD3001`), not for reachability.
- Launcher playsets/worksets and DLC enablement beyond `dlc_load.json`; all installed DLC
  content directories are mounted so their script is visible.
- Per-file load-order subtleties the engine applies beyond directory-level `replace_path`.
- Scripted callables invoked directly by the engine outside script (`callgraph` roots are
  calls made outside scripted definitions; `$`-dynamic calls are reported).

## Known diagnostic limits

- **Literal alternatives in call context.** Inside a definition's `trigger`/effect blocks a
  key can be declared twice by the type rule (`phase = enum[phases]` and the literal
  `phase = no`). Calls inside those blocks are checked against the built-in trigger alias
  shape, which does not carry the type rule's literal alternative, so a value such as
  `phase = no` may be reported although the enclosing rule accepts it.
- **Engine-defined value lists.** A few CWTools `value[...]` sets are lists the engine owns
  (for example `value[ai_template_roles]`); the pinned config models them incompletely, so
  roles the game accepts but the list lacks are still reported (`TPD1007`). Static enums are
  otherwise open to names the project defines as content symbols.
- **Tag-typed scope fields.** CWTools models some scope fields (`add_opinion_modifier.target`,
  `white_peace.tag`, ...) as `enum[country_tags]`. Run-time scope expressions are accepted
  through scope detection and project/event-target names; a few multi-word dynamic targets
  can still surface as complex-enum value errors when they are collected outside rule-shape
  traversal.
- **Repeated optional blocks.** Two occurrences of a field that the rule declares `0..1`
  (for example `available` or `search_filters` inside a focus) are reported even where the
  engine tolerates the repetition.
- **Variant-guard warnings.** `TPD3001` models focus trees selected by game rules; mods with
  large tree-selection systems can produce many "reachable without guard" warnings that are
  design-level and should be reviewed rather than bulk-fixed.
- **Residual schema gaps.** Fields that the pinned config models only partially (some
  `on_action` blocks, `ai_strategy` extensions, country-leader traits) stay reported as
  unknown fields (`TPD1006`); types with no rule at all are no longer field-checked.

## Environment

- Real-game tests are skipped when no game installation is available; TypePDX does not
  download or synthesize game files.
- Launcher/DLC state depends on the local Paradox documents directory. A missing or
  unreadable configuration produces warnings and may not match the launcher exactly.

