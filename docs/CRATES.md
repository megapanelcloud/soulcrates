# Crate files

One file in `plugins/soulcrates/crates/` is one crate. The file name without `.yml` is its id
(`a-z`, `0-9`, `-`, `_`, at most 40). `/crates reload` reads the files again. A file or a prize
with a mistake is left out and named in the log.

```yaml
name: "<gold><bold>Vote Crate"
animation: csgo
icon: emerald
slot: 11
description:
  - "<gray>Thank you for voting."
key:
  material: tripwire_hook
  name: "<gold>Vote Key"
  glint: true
hologram:
  lines:
    - "{crate}"
    - "<gray>Right-click: <white>open</white>"
prizes:
  cookies:
    weight: 30
    items:
      - {material: cookie, amount: 24}
  experience:
    name: "<white>200 Experience"
    icon: experience_bottle
    weight: 10
    commands:
      - "execute as %player% run experience add @s 200 points"
```

## The crate

| Key | Default | Meaning |
|---|---|---|
| `name` | the id | Shown name (MiniMessage) |
| `animation` | `csgo` | `csgo`, `roulette`, `wheel`, `wonder`, `cosmic` or `quick` |
| `icon` | `chest` | [Item](#items) in the `/crates` menu |
| `slot` | next free | Slot in the menu, 0 to 53 |
| `listed` | `true` | Whether the menu shows the crate |
| `description` | none | Lore in the menu |
| `key` | a tripwire hook | The key [item](#items) |
| `keys-per-open` | `1` | Keys one opening costs |
| `picks` | `3` | `cosmic`: boxes to pick, at most 9. Each gives one prize |
| `mass-open` | `10` | `quick`: openings at once when sneaking, at most 64 |
| `hologram.lines` | none | Floating text above crate blocks; `{crate}` is the name |
| `hologram.height` | `1.25` | Height above the block |
| `prizes` | required | At least one, at most 140 |

A crate block takes key items first and then virtual keys, the menu and commands the other way
round. The two kinds are never added up for one opening.

## More than one language

`name`, `description`, `lore` and `hologram.lines` may come in further languages: add the same
key with the language at the end, either a language (`name_de`) or one country's form of it
(`name_de_at`). This works for the crate, its `key`, each prize, its `icon`, and the rarities in
`config.yml`.

```yaml
name: "<gold><bold>Vote Crate"
name_de: "<gold><bold>Vote-Kiste"
description:
  - "<gray>Thank you for voting."
description_de:
  - "<gray>Danke fürs Voten."
```

Players read the variant for their client's language, otherwise the plain key. A language also
needs its file in `lang/` (English and German are built in). Names and lore written onto the
items that are handed out, key items included, are those of the plain keys.

## Prizes

Each entry under `prizes` has a name of its own (`a-z`, `0-9`, `-`, `_`), used to remember limits.
Changing it starts the limits anew.

| Key | Default | Meaning |
|---|---|---|
| `weight` | required | Chance relative to the other prizes, above 0 |
| `items` | none | [Items](#items) to give |
| `commands` | none | Console commands; `%player%` and `{random:1-10}` are filled in. `%player%` is the winner's UUID, never the name |
| `name` | from the item | Shown name |
| `icon` | the first item | Item shown in menus |
| `rarity` | `common` | A rarity of `config.yml`: colour, pane, sound, announcement |
| `announce` | from rarity | Whether the whole server hears of a win |
| `limit-player` | none | How often one player can win it |
| `limit-server` | none | How often it can be won at all |
| `blocked-permission` | none | Players with this permission cannot win it |

A prize needs items or commands. Commands run on the console, a moment after the opening: only
once the player's saved data holds that the key is gone, so a crash never runs one twice. A crash
right after that can lose the command; items are not affected. A player who leaves first gets it
at the next join.

`%player%` is a UUID, since a name
can read like a selector. Vanilla commands for players do not take a UUID directly: run them as
the player, `execute as %player% run give @s diamond`. Commands of other plugins need to accept a
UUID.

## Items

An item is a material name (`diamond`) or a map:

```yaml
material: diamond_pickaxe
amount: 1
name: "<aqua>Excavator"
lore: ["<gray>Digs well."]
enchantments: {efficiency: 5, unbreaking: 3}
unbreakable: true
glint: true
custom-model-data: 7
item-model: "mypack:excavator"
head-texture: "<base64 texture value, for player_head>"
components:
  max_damage: "500"
```

`components` takes any item component with its value in SNBT.
