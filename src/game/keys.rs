//! Giving, taking and sending keys, also to players who are offline.
//!
//! The functions with a `ctx` run on the player's owner.

use std::time::{SystemTime, UNIX_EPOCH};

use soulshale_plugin::prelude::*;
use soulshale_plugin::{Player, Uuid, raw};

use crate::game::{items, wallet};
use crate::logic::booking;
use crate::logic::ledger::Kind;
use crate::logic::spec::CrateDef;
use crate::state::{Core, id};
use crate::storage::DataFile;

/// Adds keys to an online player and says where they went: the name of the text that tells
/// it. Key items that do not fit, or cannot be built, become virtual keys, so nothing is ever
/// dropped on the ground or lost. On an error nothing was added.
fn add(
    core: &Core,
    ctx: &Ctx<'_>,
    player: Uuid,
    def: &CrateDef,
    kind: Kind,
    amount: u32,
) -> Result<&'static str> {
    let mut instead = "received-virtual";
    if kind == Kind::Physical && wallet::alive(ctx, player) {
        let built = core
            .seal(&def.id)
            .ok_or_else(|| Error::msg("key-secrets.txt is damaged"))
            .and_then(|secret| items::keys(def, amount, &secret));
        match built {
            Ok(stacks) if wallet::free_slots(ctx, player)? >= stacks.len() => {
                for stack in &stacks {
                    ctx.player(player).give(stack)?;
                }
                return Ok("received");
            }
            Ok(_) => {}
            Err(e) => {
                soulshale_plugin::warn!("no key item for {}, giving virtual keys: {e}", def.id);
                instead = "received-no-item";
            }
        }
    }
    let balance = wallet::balance(ctx, player, &def.id)?;
    wallet::set_balance(core, ctx, player, &def.id, balance.saturating_add(i64::from(amount)))?;
    Ok(if kind == Kind::Physical { instead } else { "received" })
}

fn tell(core: &Core, player: Uuid, def: &CrateDef, message: &str, amount: u32) -> Result<()> {
    let amount = amount.to_string();
    let values = [("amount", amount.as_str()), ("key", key_name(def))];
    Player::new(player).send(core.catalog().lang.message(player, message, &values))
}

/// Adds keys to an online player and tells it.
pub fn give(core: &Core, ctx: &Ctx<'_>, player: Uuid, def: &CrateDef, kind: Kind, amount: u32) -> Result<()> {
    let message = add(core, ctx, player, def, kind, amount)?;
    tell(core, player, def, message, amount)
}

/// The key's name for messages.
#[must_use]
pub fn key_name(def: &CrateDef) -> &str {
    def.key.name.as_deref().unwrap_or(&def.name)
}

/// How many keys of a kind the player has.
pub fn count(core: &Core, ctx: &Ctx<'_>, player: Uuid, crate_id: &str, kind: Kind) -> Result<i64> {
    match kind {
        Kind::Virtual => wallet::balance(ctx, player, crate_id),
        Kind::Physical => wallet::physical(core, ctx, player, crate_id).map(i64::from),
    }
}

/// Takes up to `amount` keys; returns how many.
pub fn take(
    core: &Core,
    ctx: &Ctx<'_>,
    player: Uuid,
    crate_id: &str,
    kind: Kind,
    amount: u32,
) -> Result<u32> {
    let have = count(core, ctx, player, crate_id, kind)?;
    let taken = booking::takeable(have, amount);
    match kind {
        Kind::Virtual => wallet::set_balance(core, ctx, player, crate_id, have - i64::from(taken))?,
        Kind::Physical => {
            if !wallet::take_physical(core, ctx, player, crate_id, taken)? {
                return Ok(0);
            }
        }
    }
    Ok(taken)
}

/// Keeps a change for a player who is offline.
pub fn keep_for_later(core: &Core, player: Uuid, crate_id: &str, kind: Kind, amount: i64) {
    core.data().ledger.add(now(), id(player), crate_id, kind, amount);
    core.save(DataFile::Waiting);
}

fn now() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis());
    i64::try_from(since).unwrap_or(0)
}

/// Applies what waited for this player. Each entry is noted in the player's data on its own;
/// one that cannot be applied now is deferred and comes again at the next join.
pub fn apply_waiting(core: &Core, ctx: &Ctx<'_>, player: Uuid) -> Result<()> {
    let seen = wallet::seen(ctx, player)?;
    let (entries, mut changed) = {
        let mut data = core.data();
        let data = &mut *data;
        data.ledger.take_for(id(player), seen, &data.applied)
    };
    let catalog = core.catalog();
    for entry in &entries {
        let applied = match catalog.find(&entry.crate_id) {
            None => Err(Error::msg("there is no such crate")),
            Some(def) => {
                // Noted before anything moves; deferring gives the entry a higher number.
                wallet::set_seen(ctx, player, entry.id)?;
                let amount = u32::try_from(entry.amount.unsigned_abs()).unwrap_or(u32::MAX);
                if entry.amount >= 0 {
                    add(core, ctx, player, def, entry.kind, amount).map(|message| {
                        // The keys are there; a message that fails changes nothing.
                        if let Err(e) = tell(core, player, def, message, amount) {
                            soulshale_plugin::debug!("could not tell about waiting keys: {e}");
                        }
                    })
                } else {
                    take(core, ctx, player, &def.id, entry.kind, amount).map(drop)
                }
            }
        };
        let mut data = core.data();
        match applied {
            Ok(()) => {
                data.applied.insert(entry.id);
            }
            Err(e) => {
                soulshale_plugin::warn!("keys for {} stay waiting: {e}", entry.crate_id);
                data.ledger.defer(now(), entry.id);
                changed = true;
            }
        }
    }
    if changed {
        core.save(DataFile::Waiting);
    }
    Ok(())
}

/// Moves virtual keys from one online player to another. Returns `false` if the sender has too
/// few.
pub fn transfer(
    core: &Core,
    ctx: &Ctx<'_>,
    from: Uuid,
    to: Uuid,
    def: &CrateDef,
    amount: u32,
) -> Result<bool> {
    let have = wallet::balance(ctx, from, &def.id)?;
    if have < i64::from(amount) {
        return Ok(false);
    }
    // Reading first fails for a receiver who just left, before anything is taken.
    let theirs = wallet::balance(ctx, to, &def.id)?;
    wallet::set_balance(core, ctx, from, &def.id, have - i64::from(amount))?;
    // The sender is saved first: a crash in between loses keys rather than doubling them.
    if let Err(e) = raw::players::save_live(ctx, from) {
        soulshale_plugin::warn!("could not save a player after sending keys: {e}");
    }
    let added = theirs.saturating_add(i64::from(amount));
    if let Err(e) = wallet::set_balance(core, ctx, to, &def.id, added) {
        wallet::set_balance(core, ctx, from, &def.id, have)?;
        return Err(e);
    }
    Ok(true)
}
