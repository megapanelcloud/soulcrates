//! What players use: the menu, help, previews, their keys and waiting prizes.

use std::sync::Arc;

use soulshale_plugin::prelude::*;
use soulshale_plugin::{Invocation, Player, Uuid, scheduler};

use super::{Node, Replier, crate_arg, literal, name_arg};
use crate::SoulCrates;
use crate::game::open::{self, Via};
use crate::game::{deliver, wallet};
use crate::menus;
use crate::state::{Catalog, Core};

/// Runs in the next step of the player's owner: a menu cannot open inside its command.
fn later(
    this: &SoulCrates,
    player: Uuid,
    f: impl FnOnce(&Arc<Core>, &Ctx<'_>) -> Result<()> + Send + 'static,
) -> Result<()> {
    let core = Arc::clone(&this.core);
    scheduler::run_on(Owner::of_entity(player), 0, move |ctx| f(&core, ctx))?;
    Ok(())
}

/// Whether the player may; tells it when not.
fn allowed(this: &SoulCrates, player: Uuid, node: &str) -> Result<bool> {
    let allowed = Player::new(player).has_permission(node)?;
    if !allowed {
        Replier(Some(player)).say(&this.core, "no-permission", &[])?;
    }
    Ok(allowed)
}

/// `/crates`: the menu; the console gets the help.
pub fn menu(this: &SoulCrates, ctx: &Ctx<'_>, inv: &Invocation<'_>) -> Result<i32> {
    let Ok(player) = inv.player() else {
        return help(this, ctx, inv);
    };
    let player = player.uuid();
    if allowed(this, player, "soulcrates.gui")? {
        later(this, player, move |core, ctx| menus::overview::show(core, ctx, player))?;
    }
    Ok(1)
}

/// Usage, the permission that shows it and the text's key.
const HELP: [(&str, &str, &str); 13] = [
    ("/crates", "soulcrates.gui", "help-menu"),
    ("/crates preview <crate>", "soulcrates.preview", "help-preview"),
    ("/keys [player]", "soulcrates.keys", "help-keys"),
    ("/crates transfer <player> <crate> [amount]", "soulcrates.transfer", "help-transfer"),
    ("/crates claim", "soulcrates.open", "help-claim"),
    ("/crates open <crate>", "soulcrates.command.open", "help-open"),
    ("/crates give <virtual|physical> <crate> <player> [amount]", "soulcrates.give", "help-give"),
    ("/crates giveall <virtual|physical> <crate> [amount]", "soulcrates.give", "help-giveall"),
    ("/crates take <virtual|physical> <crate> <player> [amount]", "soulcrates.take", "help-take"),
    ("/crates forceopen <crate> <player>", "soulcrates.forceopen", "help-forceopen"),
    ("/crates set <crate>", "soulcrates.set", "help-set"),
    ("/crates list", "soulcrates.list", "help-list"),
    ("/crates reload", "soulcrates.reload", "help-reload"),
];

fn help(this: &SoulCrates, _: &Ctx<'_>, inv: &Invocation<'_>) -> Result<i32> {
    let sender = Replier::of(inv);
    let catalog = this.core.catalog();
    sender.say(&this.core, "help-header", &[])?;
    for (usage, node, key) in HELP {
        if let Some(player) = sender.0
            && !Player::new(player).has_permission(node)?
        {
            continue;
        }
        let suggest = usage.split(['<', '[']).next().unwrap_or(usage);
        let text = catalog.lang.raw(key, &[]);
        let shown = crate::logic::text::escape(usage);
        let values = [("suggest", suggest), ("usage", shown.as_str()), ("text", text.as_str())];
        sender.line(&catalog.lang.raw("help-line", &values))?;
    }
    Ok(1)
}

/// The crate a command names; tells the sender when there is none.
pub fn found(core: &Core, inv: &Invocation<'_>) -> Result<Option<Arc<crate::logic::spec::CrateDef>>> {
    let name = inv.string("crate").unwrap_or_default();
    let found = core.catalog().find(name).cloned();
    if found.is_none() {
        let name = crate::logic::text::escape(name);
        Replier::of(inv).say(core, "unknown-crate", &[("crate", &name)])?;
    }
    Ok(found)
}

fn preview(this: &SoulCrates, _: &Ctx<'_>, inv: &Invocation<'_>) -> Result<i32> {
    let player = inv.player()?.uuid();
    if allowed(this, player, "soulcrates.preview")?
        && let Some(def) = found(&this.core, inv)?
    {
        later(this, player, move |core, ctx| menus::preview::show(core, ctx, player, &def.id, 0))?;
    }
    Ok(1)
}

fn claim(this: &SoulCrates, _: &Ctx<'_>, inv: &Invocation<'_>) -> Result<i32> {
    let player = inv.player()?.uuid();
    later(this, player, move |core, ctx| {
        if deliver::deliver(core, ctx, player, true)? == deliver::Outcome::Nothing {
            Replier(Some(player)).say(core, "nothing-to-claim", &[])?;
        }
        Ok(())
    })?;
    Ok(1)
}

fn open_command(this: &SoulCrates, _: &Ctx<'_>, inv: &Invocation<'_>) -> Result<i32> {
    let player = inv.player()?.uuid();
    if let Some(def) = found(&this.core, inv)? {
        open::request(&this.core, player, &def.id, Via::Remote)?;
    }
    Ok(1)
}

/// One line per crate the player has to do with. `items` is `None` for an offline player.
pub fn key_lines(catalog: &Catalog, numbers: &[(usize, i64, Option<u32>, i64)]) -> Vec<String> {
    let lines = numbers.iter().filter(|(_, v, p, o)| *v > 0 || p.is_some_and(|p| p > 0) || *o > 0);
    let lines: Vec<String> = lines
        .filter_map(|(index, virtual_keys, items, opened)| {
            let def = catalog.crates.get(*index)?;
            let (virtual_keys, opened) = (virtual_keys.to_string(), opened.to_string());
            let mut values =
                vec![("crate", def.name.as_str()), ("virtual", &virtual_keys), ("opened", &opened)];
            let items = items.map(|i| i.to_string());
            let key = match &items {
                Some(items) => {
                    values.push(("physical", items));
                    "keys-line"
                }
                None => "keys-line-offline",
            };
            Some(catalog.lang.raw(key, &values))
        })
        .collect();
    if lines.is_empty() { vec![catalog.lang.raw("keys-none", &[])] } else { lines }
}

/// The key list of an online player, sent to `to`. Runs on the player's owner.
fn list_online(core: &Core, ctx: &Ctx<'_>, player: Uuid, to: Replier) -> Result<()> {
    let catalog = core.catalog();
    let mut numbers = Vec::new();
    for (index, def) in catalog.crates.iter().enumerate() {
        numbers.push((
            index,
            wallet::balance(ctx, player, &def.id)?,
            Some(wallet::physical(ctx, player, &def.id)?),
            wallet::opened(ctx, player, &def.id)?,
        ));
    }
    let name = Player::new(player).name()?;
    to.say(core, "keys-header", &[("player", &name)])?;
    key_lines(&catalog, &numbers).iter().try_for_each(|line| to.line(line))
}

fn own_keys(this: &SoulCrates, ctx: &Ctx<'_>, inv: &Invocation<'_>) -> Result<i32> {
    let player = inv.player()?.uuid();
    if allowed(this, player, "soulcrates.keys")? {
        list_online(&this.core, ctx, player, Replier(Some(player)))?;
    }
    Ok(1)
}

fn other_keys(this: &SoulCrates, _: &Ctx<'_>, inv: &Invocation<'_>) -> Result<i32> {
    let to = Replier::of(inv);
    let name = inv.string("player").unwrap_or_default();
    let own = to.0.map(Player::new).and_then(|p| p.name().ok());
    let node = if own.is_some_and(|own| own.eq_ignore_ascii_case(name)) {
        "soulcrates.keys"
    } else {
        "soulcrates.keys.others"
    };
    if let Some(player) = to.0
        && !allowed(this, player, node)?
    {
        return Ok(0);
    }
    if let Ok(target) = Player::find(name) {
        let target = target.uuid();
        later(this, target, move |core, ctx| list_online(core, ctx, target, to))?;
        return Ok(1);
    }
    super::keys::offline_keys(&this.core, to, name)?;
    Ok(1)
}

/// `/keys [player]`.
pub fn keys_alias(node: Node) -> Node {
    node.executes(own_keys).then(name_arg().executes(other_keys))
}

/// Adds the player commands to `/crates`.
pub fn add(root: Node) -> Node {
    root.then(literal("help").executes(help))
        .then(literal("preview").then(crate_arg().executes(preview)))
        .then(keys_alias(literal("keys")))
        .then(literal("claim").requires("soulcrates.open").executes(claim))
        .then(literal("open").requires("soulcrates.command.open").then(crate_arg().executes(open_command)))
}
