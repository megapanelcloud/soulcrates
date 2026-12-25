# Agent guide for this plugin

This repository is a plugin for [Soulshale](https://github.com/hthoene/soulshale), a Minecraft
Java server. Before you change anything, read the guide
[Building plugins with an AI agent](https://github.com/hthoene/soulshale/blob/dev/docs/plugins-agents.md).
It explains owners and threads, where to look up events and functions, and the rules below
with examples.

## This plugin

- Kind: native (Rust)
- Oldest Soulshale release supported: `v0.1.0-beta.39+mc26.4.1` (the SDK is pinned to it in
  `Cargo.toml`)
- Build: `cargo build --release`; `scripts/package.sh` writes the `.soul` package
- Test: `cargo test` for the logic; on a local server with
  [soulshale-bots](https://github.com/hthoene/soulshale-bots), with soulshale-placeholders
  installed and players in two worlds. After a change of the booking or the menus: close, open a
  chest and a crafting table, quit, die, change worlds, reload, restart and `kill -9` while an
  animation runs
- Licences: after every change of `Cargo.lock` or `rust-toolchain.toml` run
  `scripts/third-party-licenses.py` (Python 3) and commit `THIRD_PARTY_LICENSES`;
  `scripts/package.sh` packs it.

## Layout

| Where | What |
|---|---|
| `src/lib.rs` | Start and registration, nothing else |
| `src/config.rs` | Typed settings with defaults and `config-version` |
| `src/lang.rs` | Messages of `lang/` |
| `src/catalog.rs` | Everything read from the files, once per language |
| `src/logic/` | Rules without SDK calls, unit-tested; knows none of the other parts |
| `src/commands/`, `src/events/`, `src/menus/` | Commands, what the player does, screens |
| `src/game/` | Keys, openings, prizes and holograms in the running game |
| `src/storage.rs` | The only module that loads and saves files |
| `src/state.rs` | What the plugin holds while it runs |
| `src/placeholders.rs` | The placeholder API |
| `defaults/` | Default config, texts and crates |

A new feature gets a file of its own.

## Code rules

- Everything in the repository is in English: code, names, comments, logs, docs, commit messages.
  Translations are the only exception.
- Rust edition 2024; `rust-toolchain.toml` and the SDK tag follow the supported Soulshale release.
- At most 400 lines per file and 80 per function, tests not counted.
- Before handing over: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`,
  `cargo test`.
- No `unwrap`, `expect` or `panic` outside tests. Return errors and log them so that they can be
  understood.
- Never block the server: files, databases and the internet belong in the background. Hold no lock
  of your own across a call into the server.
- No dupes: take items or money first, check that it worked, then give.
- Unit tests for all logic, and a run on a test server.
- Dependencies only when really needed, with a fitting licence, a fixed version and `Cargo.lock` in
  the repository.
- Never: credentials in the code, dead code, copied blocks.

## Rules of the platform

- **Look it up, don't guess.** Check every API in the SDK source or `cargo doc --open`; do not
  assume a Paper API exists.
- **No main thread.** Callbacks run on the owner of their subject with a context valid only
  during the call. Never block in a callback; files go to the writer thread.
- **Keys before prizes.** The key is taken and the owed prize recorded in the player's data in the
  same step; items are given only together with removing that record. An animation never decides
  anything.
- **One source of odds.** The draw and the chances shown both read `logic/draw.rs`.
- **Menus stay closed boxes.** Cancel every click and drag while a menu of the plugin is open.
- **Write only into the own menu.** A slot write goes into whatever the player has open: write
  through `menus::set`, which checks the session's token in the first slot.
- **Menus open in a task** on the player's owner, not inside a command.
- **Console commands get the UUID**, never a player name or text a player typed.
- **No panics on input.** Check lengths and ranges of everything from players, commands, configs
  and files.
- **Texts.** Messages come from `lang/`, crate texts from the crate files. Whatever a player reads
  comes from that player's edition of the catalog; stored data, key items and payouts use the
  default one.
- **Compatibility.** SemVer for the plugin, a changelog entry per release; keep the SDK pinned to
  the oldest supported Soulshale release. Keep the format of crate files, saved data, the
  commands, permissions and config keys.
- **Keep the docs true.** README: commands, permissions, config keys, placeholders, supported
  Soulshale versions. `docs/CRATES.md`: everything a crate file can hold.

## Before a release

Run the checklist in
[Before publishing](https://github.com/hthoene/soulshale/blob/dev/docs/plugins-agents.md#10-before-publishing).
To list the plugin on [soulshale.org/plugins](https://soulshale.org/plugins): public GitHub
repository, topic `soulshale-plugin`, a short description.
