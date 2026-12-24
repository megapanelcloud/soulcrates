# Changelog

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
