//! A player's keys, counters and owed prizes. Everything lives in the player's own data, which
//! is saved together with the inventory: taking a key item and writing down the prize are
//! always saved as one.
//!
//! All functions run on the player's owner.

use soulshale_plugin::prelude::*;
use soulshale_plugin::{ItemStack, Uuid};

use crate::game::items;
use crate::logic::pending::Pending;
use crate::state::{Core, id, lock};

/// The main inventory slots, as `/item` names them.
fn inventory() -> impl Iterator<Item = String> {
    (0..36).map(|i| format!("container.{i}"))
}

fn number(ctx: &Ctx<'_>, player: Uuid, key: &str) -> Result<i64> {
    Ok(ctx.entity(player).get_data::<i64>(key)?.unwrap_or(0))
}

/// The virtual keys of a crate.
pub fn balance(ctx: &Ctx<'_>, player: Uuid, crate_id: &str) -> Result<i64> {
    number(ctx, player, &format!("keys_{crate_id}")).map(|n| n.max(0))
}

/// Sets the virtual keys of a crate.
pub fn set_balance(core: &Core, ctx: &Ctx<'_>, player: Uuid, crate_id: &str, keys: i64) -> Result<()> {
    let keys = keys.max(0);
    ctx.entity(player).put_data(&format!("keys_{crate_id}"), keys)?;
    lock(&core.stats).entry(id(player)).or_default().keys.insert(crate_id.to_owned(), keys);
    Ok(())
}

/// How often the player opened a crate.
pub fn opened(ctx: &Ctx<'_>, player: Uuid, crate_id: &str) -> Result<i64> {
    number(ctx, player, &format!("opened_{crate_id}"))
}

/// Counts openings.
pub fn add_opened(core: &Core, ctx: &Ctx<'_>, player: Uuid, crate_id: &str, count: i64) -> Result<()> {
    let total = opened(ctx, player, crate_id)?.saturating_add(count);
    ctx.entity(player).put_data(&format!("opened_{crate_id}"), total)?;
    lock(&core.stats).entry(id(player)).or_default().opened.insert(crate_id.to_owned(), total);
    Ok(())
}

/// How often the player won a limited prize.
pub fn won(ctx: &Ctx<'_>, player: Uuid, crate_id: &str, prize: &str) -> Result<u32> {
    let count = number(ctx, player, &format!("won_{crate_id}.{prize}"))?;
    Ok(u32::try_from(count.max(0)).unwrap_or(u32::MAX))
}

/// Counts a win of a limited prize.
pub fn add_won(ctx: &Ctx<'_>, player: Uuid, crate_id: &str, prize: &str) -> Result<()> {
    let total = i64::from(won(ctx, player, crate_id, prize)?) + 1;
    ctx.entity(player).put_data(&format!("won_{crate_id}.{prize}"), total)
}

fn record(ctx: &Ctx<'_>, player: Uuid, key: &str) -> Result<Option<Pending>> {
    let Some(bytes) = ctx.entity(player).get_data::<Vec<u8>>(key)? else {
        return Ok(None);
    };
    match Pending::decode(&bytes) {
        Some(pending) => Ok(Some(pending)),
        // Kept: a newer version of the plugin may read it.
        None => Err(Error::msg("the player's waiting prize cannot be read")),
    }
}

fn set_record(ctx: &Ctx<'_>, player: Uuid, key: &str, pending: Option<&Pending>) -> Result<()> {
    match pending {
        Some(pending) => ctx.entity(player).put_data(key, pending.encode()),
        None => ctx.entity(player).remove_data(key),
    }
}

/// The prizes owed to the player.
pub fn pending(ctx: &Ctx<'_>, player: Uuid) -> Result<Option<Pending>> {
    record(ctx, player, "pending")
}

/// Writes or clears the owed prizes.
pub fn set_pending(ctx: &Ctx<'_>, player: Uuid, pending: Option<&Pending>) -> Result<()> {
    set_record(ctx, player, "pending", pending)
}

/// The last number of the offline key ledger this player's data holds.
pub fn seen(ctx: &Ctx<'_>, player: Uuid) -> Result<i64> {
    number(ctx, player, "seen")
}

/// Remembers it.
pub fn set_seen(ctx: &Ctx<'_>, player: Uuid, number: i64) -> Result<()> {
    ctx.entity(player).put_data("seen", number)
}

/// The number of the last prize commands taken from what is owed.
pub fn ran(ctx: &Ctx<'_>, player: Uuid) -> Result<i64> {
    number(ctx, player, "ran")
}

/// Remembers it, next to the record that no longer holds the commands.
pub fn set_ran(ctx: &Ctx<'_>, player: Uuid, number: i64) -> Result<()> {
    ctx.entity(player).put_data("ran", number)
}

/// Prize commands that were taken but did not run yet.
pub fn due(ctx: &Ctx<'_>, player: Uuid) -> Result<Option<Pending>> {
    record(ctx, player, "due")
}

/// Writes or clears them.
pub fn set_due(ctx: &Ctx<'_>, player: Uuid, due: Option<&Pending>) -> Result<()> {
    set_record(ctx, player, "due", due)
}

/// The mark of the last transfer this player sent.
pub fn sent(ctx: &Ctx<'_>, player: Uuid) -> Result<i64> {
    number(ctx, player, "sent")
}

/// Remembers it, next to the balance the keys left.
pub fn set_sent(ctx: &Ctx<'_>, player: Uuid, mark: i64) -> Result<()> {
    ctx.entity(player).put_data("sent", mark)
}

/// Whether a stack pays for a crate: its key, with the secret of this server.
fn pays(core: &Core, stack: &ItemStack, crate_id: &str) -> bool {
    if items::key_of(stack).as_deref() != Some(crate_id) {
        return false;
    }
    // Read first: no lock is held over a call into the server.
    let presented = items::seal_of(stack);
    core.data().seals.genuine(crate_id, &presented)
}

/// Whether the player carries key items of a crate that do not pay: made with an earlier
/// secret, on another server, or made up.
pub fn invalid_keys(core: &Core, ctx: &Ctx<'_>, player: Uuid, crate_id: &str) -> Result<bool> {
    let entity = ctx.entity(player);
    for slot in inventory().chain(["weapon.offhand".to_owned()]) {
        let stack = entity.slot(&slot)?;
        if items::key_of(&stack).as_deref() == Some(crate_id) && !pays(core, &stack, crate_id) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The key items of a crate in the inventory and the off hand.
pub fn physical(core: &Core, ctx: &Ctx<'_>, player: Uuid, crate_id: &str) -> Result<u32> {
    let entity = ctx.entity(player);
    let mut count = 0u32;
    for slot in inventory().chain(["weapon.offhand".to_owned()]) {
        let stack = entity.slot(&slot)?;
        if pays(core, &stack, crate_id) {
            count = count.saturating_add(stack.count()?);
        }
    }
    Ok(count)
}

/// Takes key items, the held stack first. `false`, with nothing taken, if there are too few.
pub fn take_physical(core: &Core, ctx: &Ctx<'_>, player: Uuid, crate_id: &str, amount: u32) -> Result<bool> {
    if physical(core, ctx, player, crate_id)? < amount {
        return Ok(false);
    }
    let entity = ctx.entity(player);
    let mut left = amount;
    let order = ["weapon.mainhand".to_owned(), "weapon.offhand".to_owned()];
    for slot in order.into_iter().chain(inventory()) {
        if left == 0 {
            break;
        }
        let stack = entity.slot(&slot)?;
        if !pays(core, &stack, crate_id) {
            continue;
        }
        let have = stack.count()?;
        let used = have.min(left);
        stack.set_count(have - used)?;
        entity.set_slot(&slot, &stack)?;
        left -= used;
    }
    Ok(left == 0)
}

/// The empty slots of the main inventory.
pub fn free_slots(ctx: &Ctx<'_>, player: Uuid) -> Result<usize> {
    let entity = ctx.entity(player);
    let mut free = 0;
    for slot in inventory() {
        free += usize::from(entity.slot(&slot)?.is_empty());
    }
    Ok(free)
}

/// Whether the player is alive: nothing may be given to the dead, their items are already
/// dropped.
pub fn alive(ctx: &Ctx<'_>, player: Uuid) -> bool {
    ctx.entity(player).health().is_ok_and(|health| health > 0.0)
}

/// Copies the player's numbers for the placeholders.
pub fn remember(core: &Core, ctx: &Ctx<'_>, player: Uuid) -> Result<()> {
    let catalog = core.catalog();
    let mut stats = crate::state::Stats::default();
    for def in &catalog.crates {
        stats.keys.insert(def.id.clone(), balance(ctx, player, &def.id)?);
        stats.opened.insert(def.id.clone(), opened(ctx, player, &def.id)?);
    }
    lock(&core.stats).insert(id(player), stats);
    Ok(())
}
