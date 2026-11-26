# Third-party provenance

TypePDX uses one third-party data set as a git submodule; all code in this repository is
first-party. This page records what is shipped, what is generated and which artifacts are
committed.

## Vendored data: CWTools configuration

The game's scripting interface is described by
[`cwtools/cwtools-hoi4-config`](https://github.com/cwtools/cwtools-hoi4-config) (MIT,
Copyright (c) 2018 tboby). It is checked out as a submodule at
`third_party/cwtools-hoi4-config/`. The pinned revision is recorded in
`third_party/cwtools.lock` (`repo`, `commit`, `pinned_at`); the current pin is commit
`297dd69c42aabe10078a8b7ab7f2d07ee631d4ef` (pinned 2026-11-24).

The configuration is used only as schema data: effect/trigger signatures, scopes,
modifiers, content-type extraction rules, subtypes, cardinalities, enums, value sets and
links. TypePDX does not include CWTools code, and schema generation is its own staged
builder.

## Generated and committed artifacts

| Artifact | Source | Committed? |
|---|---|---|
| `generated/schema.summary.json` | schema tables from the pinned config | yes; digest is a CI contract |
| `generated/jump_table.summary.json` | dispatch table over schema symbols (+ project scripted functions when a game is supplied) | yes; digest is a CI contract |
| `target/schema.json` | full schema JSON (`typepdx schema --out`) | no |
| `target/jump_table.json` | full dispatch table | no |
| `.typepdx/cache/` | layered CLI caches | no |

Current digests: schema `7a50baa90566758355997928a9db87b3b8f1b92456945ac2398446c2fe3d5cb5`,
jump table `3017815625130919c7774cb7eeb3dd854d3292896fdabcf52fddf92e71bce5e5` (1533 entries,
39 collisions). Regenerate with `cargo xtask gen-schema` and `cargo xtask jump-table`; verify
with `cargo xtask ci`.

## Local resources

Real-game checks read a Hearts of Iron IV installation (Steam or `HOI4_DIR`) and
`Documents/Paradox Interactive/Hearts of Iron IV/` (`dlc_load.json`). Nothing from the game
is copied into this repository, and commands never write into the game or mod directories.

## No vendored source clones

The repository intentionally does not contain read-only clones of other projects (for
example rustc, ruff or rust-analyzer). `cargo xtask tidy` fails if a `reference/` directory
reappears.

## License

TypePDX is licensed under the Apache License, Version 2.0 ([LICENSE](../../LICENSE)). The
CWTools config submodule keeps its own MIT license
(`third_party/cwtools-hoi4-config/LICENSE`); see [THIRD_PARTY_NOTICES.md](../../THIRD_PARTY_NOTICES.md).
