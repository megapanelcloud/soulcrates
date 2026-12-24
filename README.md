# SoulCrates

Crates that players open with keys to win prizes, for [Soulshale](https://soulshale.org) servers:
animated openings, previews with the real chances, virtual and item keys, and limits. It is a
native plugin written in Rust, and a port of the idea and feature set of
[CrazyCrates](https://github.com/Crazy-Crew/CrazyCrates) by CrazyCrew (MIT).

**Version 0.1.0**, built against Soulshale `0.1.0-beta.38` for Minecraft `26.4.1` (plugin API `1.0`).

<img src="docs/images/icon.png" width="96" alt="MegaPanel logo">

![Six crate blocks with floating names](docs/images/crates.png)

> [!TIP]
> **Need a Minecraft server?** Host your Soulshale server at [MegaPanel](https://megapanel.cloud/): free Soulshale package, plugins, console and backups in one panel.

| The crate menu (`/crates`) | A preview (left click on a crate) |
|---|---|
| ![The menu with six crates](docs/images/menu.png) | ![The prizes of the vote crate](docs/images/preview.png) |
| **An opening (`csgo`)** | **Picking boxes (`cosmic`)** |
| ![A row of prizes rolling past a pointer](docs/images/csgo.png) | ![Three of 27 boxes picked](docs/images/cosmic-pick.png) |

![The title and chat message after winning](docs/images/win.png)

The pictures show a Soulshale `0.1.0-beta.38` server with the default files, taken with
[minecraft-web-client](https://github.com/zardoy/minecraft-web-client), a browser client that
draws menus and floating texts itself. The official client looks a little different; the web
client, for example, leaves out the last line of the floating text above a crate.

## Features

- Six ways to open: `csgo` (a rolling row), `roulette` (one flickering slot), `wheel`,
  `wonder` (a menu that empties until one prize is left), `cosmic` (pick boxes) and `quick`
  (no menu, sneak for several at once).
- Crate blocks with floating texts: right-click opens, left-click shows the prizes.
- Virtual keys (a balance) and physical keys (items). Keys are recognised by data only plugins
  can write: a renamed item is never a key.
- Previews show each prize's chance, worked out from the same weights as the draw.
- Items with enchantments, names and lore, player heads and any item component; console commands
  as prizes.
- Limits per player and per server, prizes blocked by a permission, rarities with colours,
  sounds and announcements.
- English and German texts, all editable.

## Installation

1. Put `soulcrates-<version>.soul` (from the releases of this repository; Linux x86_64) into the
   server's `plugins/` folder.
2. Start the server. `plugins/soulcrates/` then has `config.yml`, `lang/` and six example crates
   in `crates/`.
3. Look at a block and run `/crates set starter`.
4. Give keys: `/crates give virtual starter <player> 3`.

Optional: a permission plugin such as `soulshale-perms`, and
[soulshale-placeholders](https://github.com/MobilGame06/soulshale-placeholders).

To remove a crate block, sneak and break it in creative mode, or look at it and run
`/crates unset`.

## Commands and permissions

`/crate` works like `/crates`.

| Command | Permission | Default | What it does |
|---|---|---|---|
| `/crates` | `soulcrates.gui` | everyone | The crate menu |
| `/crates preview <crate>` | `soulcrates.preview` | everyone | What a crate holds, with chances |
| `/keys`, `/crates keys` | `soulcrates.keys` | everyone | Your keys and openings |
| `/keys <player>` | `soulcrates.keys.others` | operators | A player's keys, also offline |
| `/crates transfer <player> <crate> [amount]` | `soulcrates.transfer` | everyone | Sends virtual keys to an online player |
| `/crates claim` | `soulcrates.open` | everyone | Takes a prize that did not fit before |
| `/crates open <crate>` | `soulcrates.command.open` | operators | Opens a crate without its block |
| `/crates give <virtual\|physical> <crate> <player> [amount]` | `soulcrates.give` | operators | Gives keys, also to offline players |
| `/crates giveall <virtual\|physical> <crate> [amount]` | `soulcrates.give` | operators | Gives everyone online keys |
| `/crates take <virtual\|physical> <crate> <player> [amount]` | `soulcrates.take` | operators | Takes keys |
| `/crates forceopen <crate> <player>` | `soulcrates.forceopen` | operators | Opens a crate for a player for free |
| `/crates set <crate>` | `soulcrates.set` | operators | Makes the block you look at a crate |
| `/crates unset` | `soulcrates.set` | operators | Makes it an ordinary block again |
| `/crates list` | `soulcrates.list` | operators | All crates and their blocks |
| `/crates reload` | `soulcrates.reload` | operators | Reads all files again |

`soulcrates.open` (everyone) allows opening crates at all. Players with
`soulcrates.exclude.giveall` (nobody by default) are left out by `giveall`.

Players may send their virtual keys to each other, and so also between their own accounts. Deny
`soulcrates.transfer` if keys should stay with whoever got them.

Soulshale has no way to ask whether another plugin hides (vanishes) a player: such a player can
still be sent keys by name, and a rare win of theirs is still announced.

## Placeholders

With [soulshale-placeholders](https://github.com/MobilGame06/soulshale-placeholders), other
plugins can show these values, and your own texts in `lang/` and the crate files may use
placeholders of other plugins.

| Placeholder | Example | Value |
|---|---|---|
| `%soulcrates_keys_<crate>%` | `%soulcrates_keys_vote%` | Virtual keys for a crate |
| `%soulcrates_keys_total%` | | Virtual keys for all crates |
| `%soulcrates_opened_<crate>%` | `%soulcrates_opened_vote%` | Openings of a crate |
| `%soulcrates_opened_total%` | | Openings of all crates |

They answer for online players.

## Configuration

| File | What is in it |
|---|---|
| `config.yml` | `language` (`en_us`, `de_de` or your own), `sounds`, `particles`, `holograms`, `announce-wins`, `rarities` |
| `crates/<id>.yml` | One crate each, see [docs/CRATES.md](docs/CRATES.md) |
| `lang/<language>.yml` | All messages and menu texts in [MiniMessage](https://docs.advntr.dev/minimessage/format.html) |

`locations.txt` (crate blocks), `wins.txt` (wins of prizes limited for the server) and
`keys-waiting.txt` (keys for offline players) are written by the plugin. Keys, openings and owed
prizes are part of each player's saved data.

## Keys and prizes are safe

The key is taken and the prize is decided and recorded in one step, in the same player file, before
anything is shown. The animation only shows what is already decided. Closing the menu, leaving,
dying, changing worlds, a reload or a restart lose nothing and double nothing; a prize that does
not fit waits for `/crates claim`.

Two limits of this:

- A server that is killed or crashes falls back to the last save of the player: the key and the
  prize are both as they were then. A prize with a server-wide limit may still count as won.
- Command prizes run at most once. A crash right at that moment can lose the command.

## Differences to CrazyCrates

SoulCrates is written from scratch for Soulshale. Its files are not compatible with CrazyCrates.

- Not built: the animations War, Casino, QuadCrate, FireCracker and CrateOnTheGo; re-rolling a
  prize; the in-game prize editor; database storage; migration of CrazyCrates data; starting keys;
  log files.
- Rarities only style prizes. The chance of a prize comes from its weight alone, also in cosmic
  crates.
- There are no alternative prizes: a prize a player cannot win is left out, and the chances shown
  to that player are those of the rest.
- Players may send each other keys by default.

## Building

```bash
cargo test
scripts/package.sh   # writes dist/soulcrates-<version>.soul and SHA256SUMS
```

## Credits and licence

The idea, the feature set and the names of the animations come from
[CrazyCrates](https://github.com/Crazy-Crew/CrazyCrates) by CrazyCrew and its contributors. The
code, the example crates and the texts of SoulCrates are its own.

SoulCrates is under the [MIT licence](LICENSE), see also [NOTICE](NOTICE). Licences of the
libraries in the package are in [THIRD_PARTY_LICENSES](THIRD_PARTY_LICENSES). The MegaPanel name
and logo are not covered by the MIT license.

---
Made by [MegaPanel](https://megapanel.cloud/) · Host your Soulshale server now at [megapanel.cloud](https://megapanel.cloud/)

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.
