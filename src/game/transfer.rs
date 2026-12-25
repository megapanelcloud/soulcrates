//! Sending virtual keys to another online player, in steps that never double them: the keys
//! leave the sender's data; only once the sender's file holds that are they written into the
//! key ledger; the receiver's own world then adds them in one step, as it does with keys that
//! waited. A crash before the ledger is written loses them.

use std::sync::Arc;

use soulshale_plugin::prelude::*;
use soulshale_plugin::{Player, Uuid, raw, scheduler};

use crate::game::{disk, keys, wallet};
use crate::logic::flights::{Flight, next_mark};
use crate::logic::ledger::Kind;
use crate::logic::spec::CrateDef;
use crate::logic::text::escape;
use crate::state::{Core, id, lock};
use crate::storage::DataFile;

/// Takes the keys from the sender and sends them off. Returns `false` if the sender has too
/// few. Runs on the sender's owner.
pub fn send(
    core: &Arc<Core>,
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
    let sender = escape(&Player::new(from).name()?);
    let mark = next_mark(wallet::sent(ctx, from)?, keys::now());
    wallet::set_sent(ctx, from, mark)?;
    wallet::set_balance(core, ctx, from, &def.id, have - i64::from(amount))?;
    if let Err(e) = raw::players::save_live(ctx, from) {
        wallet::set_balance(core, ctx, from, &def.id, have)?;
        return Err(e);
    }
    let (from, to, crate_id) = (id(from), id(to), def.id.clone());
    lock(&core.flights).add(from, mark, Flight { from, mark, to, crate_id, amount, sender });
    let core = Arc::clone(core);
    disk::once_it_holds(from, "sent", mark, move || land(&core, from, mark))?;
    Ok(true)
}

/// Puts a transfer into the ledger, from where the receiver gets it exactly once. Returns the
/// entry's number.
fn book(core: &Core, flight: Flight) -> i64 {
    let amount = i64::from(flight.amount);
    let entry = {
        let mut data = core.data();
        let entry = data.ledger.add(keys::now(), flight.to, &flight.crate_id, Kind::Virtual, amount);
        data.senders.insert(entry, flight.sender);
        entry
    };
    core.save(DataFile::Waiting);
    entry
}

/// Books a transfer whose sender is saved and lets the receiver's world add the keys.
fn land(core: &Arc<Core>, from: u128, mark: i64) -> Result<()> {
    let booked = {
        // Held until the entry is queued for saving, so that a stop sees it here or there.
        let mut flights = lock(&core.flights);
        flights.take(from, mark).map(|flight| (flight.to, book(core, flight)))
    };
    let Some((to, entry)) = booked else {
        return Ok(());
    };
    let (core, to) = (Arc::clone(core), Uuid::from_u128(to));
    // A receiver who left meanwhile drops the task; the entry waits for the next join.
    scheduler::run_on(Owner::of_entity(to), 0, move |ctx| receive(&core, ctx, to, entry))?;
    Ok(())
}

/// Adds what waits for the receiver, then drops the entry once the receiver's file holds it,
/// so that the ledger does not grow with every transfer. That file is written by the server's
/// next save of the player: losing the entry is all that hurries. Runs on the receiver's owner.
fn receive(core: &Arc<Core>, ctx: &Ctx<'_>, to: Uuid, entry: i64) -> Result<()> {
    keys::apply_waiting(core, ctx, to)?;
    if !core.data().applied.contains(&entry) {
        return Ok(());
    }
    let core = Arc::clone(core);
    disk::when_saved(id(to), "seen", entry, move || {
        core.data().ledger.remove(entry);
        core.save(DataFile::Waiting);
        Ok(())
    })
}

/// At a stop or reload: a transfer whose sender is saved is booked for the next join, any
/// other goes back to the sender.
pub fn close(core: &Core, ctx: &Ctx<'_>) {
    let open = lock(&core.flights).drain();
    for (_, flight) in open {
        if disk::holds(flight.from, "sent", flight.mark).unwrap_or(false) {
            book(core, flight);
        } else if let Err(e) = give_back(core, ctx, &flight) {
            soulshale_plugin::warn!(
                "{} virtual {} keys sent by {} are lost: {e}",
                flight.amount,
                flight.crate_id,
                flight.sender
            );
        }
    }
}

fn give_back(core: &Core, ctx: &Ctx<'_>, flight: &Flight) -> Result<()> {
    let from = Uuid::from_u128(flight.from);
    let have = wallet::balance(ctx, from, &flight.crate_id)?;
    let back = have.saturating_add(i64::from(flight.amount));
    wallet::set_balance(core, ctx, from, &flight.crate_id, back)
}
