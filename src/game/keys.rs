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

/// Adds keys to an online player. Key items that do not fit become virtual keys, so nothing is
/// ever dropped on the ground.
pub fn give(core: &Core, ctx: &Ctx<'_>, player: Uuid, def: &CrateDef, kind: Kind, amount: u32) -> Result<()> {
    let catalog = core.catalog();
    let subject = Player::new(player);
    let amount_text = amount.to_string();
    let values = [("amount", amount_text.as_str()), ("key", key_name(def))];
    if kind == Kind::Physical && wallet::alive(ctx, player) {
        let stacks = items::keys(def, amount)?;
        if wallet::free_slots(ctx, player)? >= stacks.len() {
            for stack in &stacks {
                ctx.player(player).give(stack)?;
            }
            return subject.send(catalog.lang.message(player, "received", &values));
        }
    }
    let balance = wallet::balance(ctx, player, &def.id)?;
    wallet::set_balance(core, ctx, player, &def.id, balance.saturating_add(i64::from(amount)))?;
    let message = if kind == Kind::Physical { "received-virtual" } else { "received" };
    subject.send(catalog.lang.message(player, message, &values))
}

/// The key's name for messages.
#[must_use]
pub fn key_name(def: &CrateDef) -> &str {
    def.key.name.as_deref().unwrap_or(&def.name)
}

/// How many keys of a kind the player has.
pub fn count(ctx: &Ctx<'_>, player: Uuid, crate_id: &str, kind: Kind) -> Result<i64> {
    match kind {
        Kind::Virtual => wallet::balance(ctx, player, crate_id),
        Kind::Physical => wallet::physical(ctx, player, crate_id).map(i64::from),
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
    let have = count(ctx, player, crate_id, kind)?;
    let taken = booking::takeable(have, amount);
    match kind {
        Kind::Virtual => wallet::set_balance(core, ctx, player, crate_id, have - i64::from(taken))?,
        Kind::Physical => {
            if !wallet::take_physical(ctx, player, crate_id, taken)? {
                return Ok(0);
            }
        }
    }
    Ok(taken)
}

/// Keeps a change for a player who is offline.
pub fn keep_for_later(core: &Core, player: Uuid, crate_id: &str, kind: Kind, amount: i64) {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis());
    let now = i64::try_from(now).unwrap_or(0);
    core.data().ledger.add(now, id(player), crate_id, kind, amount);
    core.save(DataFile::Waiting);
}

/// Applies what waited for this player.
pub fn apply_waiting(core: &Core, ctx: &Ctx<'_>, player: Uuid) -> Result<()> {
    let seen = wallet::seen(ctx, player)?;
    let (entries, changed) = {
        let mut data = core.data();
        let data = &mut *data;
        data.ledger.take_for(id(player), seen, &data.applied)
    };
    let catalog = core.catalog();
    let mut last = seen;
    for entry in &entries {
        let Some(def) = catalog.find(&entry.crate_id) else {
            soulshale_plugin::warn!("keys waited for the unknown crate {}", entry.crate_id);
            continue;
        };
        let amount = u32::try_from(entry.amount.unsigned_abs()).unwrap_or(u32::MAX);
        if entry.amount >= 0 {
            give(core, ctx, player, def, entry.kind, amount)?;
        } else {
            take(core, ctx, player, &def.id, entry.kind, amount)?;
        }
        last = last.max(entry.id);
        core.data().applied.insert(entry.id);
    }
    if last != seen {
        wallet::set_seen(ctx, player, last)?;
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
