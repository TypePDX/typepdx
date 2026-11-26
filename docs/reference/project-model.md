# Project model

Every analysis command starts from a *project*: a game installation plus an ordered list of
mods, reduced to the set of files the game would load, together with the launcher
configuration.

## Game discovery

The game root is the directory containing `common/` and `events/` (and normally
`launcher-settings.json`). `tpd_project` resolves it in this order:

1. `--game <DIR>`;
2. the `HOI4_DIR` environment variable;
3. Steam libraries from `libraryfolders.vdf` (`SteamLibrary/steamapps/common/Hearts of
   Iron IV`);
4. common Windows/Linux installation paths that contain `steamapps` or the game directory.

`discover_game_install` also reads `launcher-settings.json` for the game version. When no
installation is found, commands that need a project fail with a usage error (exit code 2).

## Layers and load order

The overlay is built from layers in order; later layers shadow earlier files with the same
relative path:

1. game root (`game <version>`);
2. `dlc/<id>/` content directories (`dlc:<id>`);
3. `integrated_dlc/<id>/` content directories (`dlc:<id>`);
4. mods in CLI order (`mod:<name>`), including mods enabled in `dlc_load.json` with
   `--enabled`.

Each effective file records its project-relative path (forward slashes), absolute path and
the winning layer label. Overlay resolution is computed once per project and shared by all
analyses.

Mods are ordered so that declared `dependencies` load before their dependents (input order
is preserved between unrelated mods); missing dependencies and dependency cycles produce
warnings. Mod descriptors may also be passed as `.mod` files.

`replace_path = "from"` in a mod descriptor replaces the whole directory: files under the
replaced directory that come from earlier layers are dropped unless the replacing mod
provides them. The model operates at directory level; per-file engine load-order handling
beyond this is outside the static model.

## World configuration space

The launcher configuration becomes a set of dimensions:

- dynamic dimensions from game rules (`common/game_rules/`), with default, options and
  required DLC;
- static dimensions: `dlc:<name>` for installed/enabled DLCs, `mod:<name>` for mods and the
  game version.

`WorldSpace` derives clauses and conditions (DNF) over these dimensions; the checker uses
them to decide whether a guarded definition is reachable under a reference's guards (for
example focus trees loaded per game-rule option). Guards are compared
case-insensitively for game-rule names and options.

## Warnings and errors

Project loading is non-fatal for recoverable problems: unknown mod paths, missing
`launcher-settings.json`, unreadable descriptors and similar conditions become warnings that
commands print to stderr as `warning: …`. Unrecoverable problems (no game found, unreadable
game root, invalid descriptor) return typed errors.

## Cache keys

Project loading participates in cache keys: the fingerprint hashes every effective file's
relative path, layer and contents (BLAKE3). Editing one file only invalidates cache entries
whose keys include that file (schema generation, index, check output, per-source build
output); same-size edits are detected because contents, not metadata, are hashed.
