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

- **Engine-defined value lists.** A few CWTools `value[...]` sets and complex enums are
  engine-owned: the pinned config models the AI role tables (`value[ai_template_roles]`)
  incompletely, and engine-generated complex-enum families (military-industrial-organization
  equipment categories such as `mio_cat_eq_all_light_tank`) are not extracted from project
  files at all. Values the game accepts but the config cannot know are still reported
  (`TPD1007` / `TPD2001`). Static enums are otherwise open to names the project
  defines as content symbols.
- **Repeated optional blocks.** Two occurrences of a field that the rule declares `0..1`
  (for example `available` or `search_filters` inside a focus) are reported even where the
  engine tolerates the repetition.
- **Residual schema gaps.** Fields that the pinned config models only partially (new
  `on_action` blocks, post-config MILITARY-INDUSTRIAL-ORGANIZATION trait subfields, newer
  decision/raid fields) stay reported as unknown fields (`TPD1006`). Definition-shaped inline
  blocks (`ai_strategy` in plans, MIO `add_trait`) are validated against their content type's
  rule; types with no rule at all are not field-checked.

## Environment

- Real-game tests are skipped when no game installation is available; TypePDX does not
  download or synthesize game files.
- Launcher/DLC state depends on the local Paradox documents directory. A missing or
  unreadable configuration produces warnings and may not match the launcher exactly.

