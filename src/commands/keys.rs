//! Giving, taking and sending keys.

use std::sync::Arc;
use std::time::Duration;

use soulshale_plugin::prelude::*;
use soulshale_plugin::{ArgType, Command, Invocation, OfflinePlayer, Player, Uuid, scheduler};

use super::player::{found, key_lines};
use super::{Node, Replier, amount, crate_arg, literal, name_arg};
use crate::SoulCrates;
use crate::game::keys::{self, key_name};
use crate::game::transfer as sending;
use crate::logic::ledger::Kind;
use crate::logic::saved::numbers;
use crate::logic::spec::CrateDef;
use crate::logic::text::escape;
use crate::state::{Core, id};

const TRANSFER_PAUSE: Duration = Duration::from_secs(2);

fn amount_of(inv: &Invocation<'_>) -> u32 {
    inv.int("amount").and_then(|a| u32::try_from(a).ok()).unwrap_or(1).clamp(1, 10_000)
}

/// A named player: online with its UUID, or known from before.
enum Target {
    Online(Uuid, String),
    Offline(Uuid, String),
}

fn target(core: &Core, to: Replier, name: &str) -> Result<Option<Target>> {
    if let Ok(player) = Player::find(name) {
        return Ok(Some(Target::Online(player.uuid(), player.name()?)));
    }
    if let Ok((player, name)) = OfflinePlayer::find(name) {
        return Ok(Some(Target::Offline(player.uuid, name)));
    }
    to.say(core, "unknown-player", &[("player", &escape(name))])?;
    Ok(None)
}

/// The words for a kind of key and for a crate's key, as `to` reads them.
fn words(core: &Core, to: Replier, def: &Arc<CrateDef>, kind: Kind) -> (String, String) {
    let catalog = core.catalog();
    let edition = to.edition(core, &catalog);
    let kind = edition.lang.raw(&format!("type-{}", kind.name()), &[]);
    (kind, key_name(edition.crate_of(def)).to_owned())
}

/// Gives keys to a player, online or not, and tells the sender.
fn give_to(
    core: &Arc<Core>,
    to: Replier,
    def: &Arc<CrateDef>,
    kind: Kind,
    target: Target,
    count: u32,
) -> Result<()> {
    let count_text = count.to_string();
    let (type_word, key_word) = words(core, to, def, kind);
    let (name, message) = match target {
        Target::Online(player, name) => {
            let (core, def) = (Arc::clone(core), Arc::clone(def));
            scheduler::run_on(Owner::of_entity(player), 0, move |ctx| {
                keys::give(&core, ctx, player, &def, kind, count)
            })?;
            (name, "given")
        }
        Target::Offline(player, name) => {
            keys::keep_for_later(core, player, &def.id, kind, i64::from(count));
            (name, "given-offline")
        }
    };
    let values =
        [("player", name.as_str()), ("amount", &count_text), ("type", &type_word), ("key", &key_word)];
    to.say(core, message, &values)
}

fn give(this: &SoulCrates, inv: &Invocation<'_>, kind: Kind) -> Result<i32> {
    let to = Replier::of(inv);
    let Some(def) = found(&this.core, inv)? else {
        return Ok(0);
    };
    let Some(target) = target(&this.core, to, inv.string("player").unwrap_or_default())? else {
        return Ok(0);
    };
    give_to(&this.core, to, &def, kind, target, amount_of(inv))?;
    Ok(1)
}

fn give_all(this: &SoulCrates, inv: &Invocation<'_>, kind: Kind) -> Result<i32> {
    let to = Replier::of(inv);
    let Some(def) = found(&this.core, inv)? else {
        return Ok(0);
    };
    let count = amount_of(inv);
    let mut given = 0u32;
    for player in Player::online()? {
        if player.has_permission("soulcrates.exclude.giveall")? {
            continue;
        }
        let (core, def, player) = (Arc::clone(&this.core), Arc::clone(&def), player.uuid());
        scheduler::run_on(Owner::of_entity(player), 0, move |ctx| {
            keys::give(&core, ctx, player, &def, kind, count)
        })?;
        given += 1;
    }
    let (count, given) = (count.to_string(), given.to_string());
    let (type_word, key_word) = words(&this.core, to, &def, kind);
    let values = [("amount", count.as_str()), ("count", &given), ("type", &type_word), ("key", &key_word)];
    to.say(&this.core, "given-all", &values)?;
    Ok(1)
}

fn take(this: &SoulCrates, inv: &Invocation<'_>, kind: Kind) -> Result<i32> {
    let to = Replier::of(inv);
    let Some(def) = found(&this.core, inv)? else {
        return Ok(0);
    };
    let Some(target) = target(&this.core, to, inv.string("player").unwrap_or_default())? else {
        return Ok(0);
    };
    let count = amount_of(inv);
    let (type_word, key_word) = words(&this.core, to, &def, kind);
    match target {
        Target::Online(player, name) => {
            let core = Arc::clone(&this.core);
            scheduler::run_on(Owner::of_entity(player), 0, move |ctx| {
                let have = keys::count(&core, ctx, player, &def.id, kind)?;
                if have < i64::from(count) {
                    let have = have.to_string();
                    return to.say(&core, "not-enough-to-take", &[("player", &name), ("have", &have)]);
                }
                let taken = keys::take(&core, ctx, player, &def.id, kind, count)?.to_string();
                let values =
                    [("player", name.as_str()), ("amount", &taken), ("type", &type_word), ("key", &key_word)];
                to.say(&core, "taken", &values)
            })?;
        }
        Target::Offline(player, name) => {
            keys::keep_for_later(&this.core, player, &def.id, kind, -i64::from(count));
            let count = count.to_string();
            let values =
                [("player", name.as_str()), ("amount", &count), ("type", &type_word), ("key", &key_word)];
            to.say(&this.core, "taken-offline", &values)?;
        }
    }
    Ok(1)
}

fn transfer(this: &SoulCrates, _: &Ctx<'_>, inv: &Invocation<'_>) -> Result<i32> {
    let from = inv.player()?;
    let to = Replier::of(inv);
    let Some(def) = found(&this.core, inv)? else {
        return Ok(0);
    };
    let Some(receiver) = inv.players("player").first().copied() else {
        return Ok(0);
    };
    let from = from.uuid();
    if id(from) == id(receiver) {
        to.say(&this.core, "transfer-self", &[])?;
        return Ok(0);
    }
    // Every transfer saves both players: not as often as somebody can type.
    if this.core.repeated(from, "transfer", TRANSFER_PAUSE) {
        to.say(&this.core, "too-fast", &[])?;
        return Ok(0);
    }
    let count = amount_of(inv);
    let core = Arc::clone(&this.core);
    scheduler::run_on(Owner::of_entity(from), 0, move |ctx| {
        // Fails for a receiver who just left, before anything is taken.
        let Ok(receiver_name) = Player::new(receiver).name() else {
            return to.say(&core, "transfer-failed", &[]);
        };
        match sending::send(&core, ctx, from, receiver, &def, count) {
            Ok(true) => {}
            Ok(false) => {
                let have = crate::game::wallet::balance(ctx, from, &def.id)?.to_string();
                let catalog = core.catalog();
                let name = &to.edition(&core, &catalog).crate_of(&def).name;
                return to.say(&core, "not-enough-to-transfer", &[("have", &have), ("crate", name)]);
            }
            Err(e) => {
                to.say(&core, "transfer-failed", &[])?;
                return Err(e);
            }
        }
        let count = count.to_string();
        let (_, key_word) = words(&core, to, &def, Kind::Virtual);
        let values = [("amount", count.as_str()), ("key", &key_word), ("player", &receiver_name)];
        to.say(&core, "transferred", &values)
    })?;
    Ok(1)
}

/// Lists the keys of a player who is offline, from the saved data and what waits for it.
pub fn offline_keys(core: &Arc<Core>, to: Replier, name: &str) -> Result<()> {
    let Some(Target::Offline(player, name)) = target(core, to, name)? else {
        return Ok(());
    };
    let core = Arc::clone(core);
    // Reading the file does not belong on a world's thread.
    scheduler::run_async(move || {
        let listed = OfflinePlayer::of(player).saved_data().and_then(|data| {
            let saved = data.map(|bytes| numbers(&bytes)).transpose().map_err(Error::msg)?;
            let saved = saved.unwrap_or_default();
            let of = |key: String| saved.get(&key).copied().unwrap_or(0);
            let catalog = core.catalog();
            let rows: Vec<_> = catalog
                .crates
                .iter()
                .enumerate()
                .map(|(index, def)| {
                    let waiting = core.data().ledger.waiting(id(player), of("seen".to_owned()), &def.id);
                    let keys = of(format!("keys_{}", def.id)).saturating_add(waiting).max(0);
                    (index, keys, None, of(format!("opened_{}", def.id)))
                })
                .collect();
            to.say(&core, "keys-header", &[("player", &name)])?;
            let edition = to.edition(&core, &catalog);
            key_lines(&catalog, edition, &rows).iter().try_for_each(|line| to.line(line))
        });
        if let Err(e) = listed {
            soulshale_plugin::warn!("could not list the keys of {name}: {e}");
        }
    })?;
    Ok(())
}

/// `<virtual|physical> <crate> [player] [amount]` below a literal.
fn kinds(
    mut node: Node,
    with_player: bool,
    run: fn(&SoulCrates, &Invocation<'_>, Kind) -> Result<i32>,
) -> Node {
    for kind in [Kind::Virtual, Kind::Physical] {
        let act = move |this: &SoulCrates, _: &Ctx<'_>, inv: &Invocation<'_>| run(this, inv, kind);
        let count: Node = amount("amount").executes(act);
        let target: Node = if with_player { name_arg().executes(act).then(count) } else { count };
        let mut crates: Node = crate_arg().then(target);
        if !with_player {
            crates = crates.executes(act);
        }
        node = node.then(Command::literal(kind.name()).then(crates));
    }
    node
}

/// Adds the key commands to `/crates`.
pub fn add(root: Node) -> Node {
    root.then(
        literal("transfer")
            .requires("soulcrates.transfer")
            // The client suggests the players it sees, so hidden ones are not listed.
            .then(
                Node::argument("player", ArgType::Player)
                    .then(crate_arg().executes(transfer).then(amount("amount").executes(transfer))),
            ),
    )
    .then(kinds(literal("give").requires("soulcrates.give"), true, give))
    .then(kinds(literal("giveall").requires("soulcrates.give"), false, give_all))
    .then(kinds(literal("take").requires("soulcrates.take"), true, take))
}
