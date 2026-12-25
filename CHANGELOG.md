# Changelog

## 0.1.5

- Every player now reads menus, messages, help, announcements and floating texts in the language
  of their client: German for `de_*`, English otherwise, also after a change while playing.
- Crate files and rarities can hold texts in more than one language (`name_de`, `lore_de`, ...).
  The shipped crates have German texts; files from an earlier version get them too, for every
  text you have not changed.
- `config.yml`: the new default is `language: auto`. A `config.yml` of an earlier version that
  says `language: en_us`, the old default, follows the clients now. To keep English for everyone,
  set `config-version: 2` and `language: en_us`. Any other language set there stays in force for
  everyone.
- Win announcements are written in each reader's language.
- Placeholders are now also filled in for lines written to the console.

## 0.1.4

- Fixed: a value of another plugin's placeholder, such as a nickname, was read as formatting.
  In a win announcement a player could put a clickable command in front of everybody. Each value
  is now shown as plain text, at most 256 characters long, in messages, menus and holograms.
- A prize command the server does not know is now named in the log together with its crate.
- Player ids in the log are now readable.

## 0.1.3

- Needs Soulshale `0.1.0-beta.39` or newer: only it can tell whether a player's saved data is
  already on disk.
- Fixed: `/crates transfer` could double virtual keys, or lose them, when the receiver's keys
  changed at the same moment, for example while they spent keys or a second player sent some from
  another world. The receiver's own world now adds the keys in one step.
- Fixed: keys on the way are only handed on once the sender's saved data no longer holds them, so
  a crash never doubles them. A normal stop sends them on or gives them back.
- Fixed: a prize command could run twice when the server was killed right after it. Commands now
  run once the player's saved data holds that the key is gone, a moment after the items. One that
  still waits when the player leaves or the server stops runs after the next join.
- Fixed: a prize command that could not be run stopped the commands after it and the news of the
  win.
- The Linux package now also runs on older distributions (glibc 2.28).

## 0.1.2

- Fixed: an unreadable line in `key-secrets.txt` was lost when the file was next saved, which made
  the key items of that crate worthless for good. The file is now left as it is.
- A player with a key item that is no longer valid is told so, instead of "you have 0".
- A new key secret is noted in the server log, without the secret.
- Key items that cannot be made now say so, instead of "your inventory is full".

## 0.1.1

- Fixed: opening a chest, a crafting table or another menu during an animation let the animation
  write its pictures into that inventory as real items.
- Fixed: a win of more than 36 stacks could never be taken. It is now handed out in parts.
- Fixed: waiting keys could be credited again at every join, or be lost when their crate failed to
  load.
- Fixed: a key in the first storage slot blocked the crafting grid of the inventory.
- Fixed: water, lava or a lost support could wash away a crate block.
- Fixed: placeholders of a new crate stayed unresolved after `/crates reload`.
- Fixed: the preview named the wrong limit of a prize with two limits.
- Key items now carry a secret of the server (`key-secrets.txt`). Key items given by 0.1.0 no
  longer count.

## 0.1.0

First version: crates with virtual and item keys, six opening animations, previews with chances,
crate blocks with floating texts, limits, command prizes, offline giving, placeholders, English
and German texts.
