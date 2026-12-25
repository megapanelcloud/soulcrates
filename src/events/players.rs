//! Joining, respawning and leaving: owed prizes and waiting keys arrive here.

use std::sync::Arc;

use soulshale_plugin::prelude::*;
use soulshale_plugin::{Concurrent, Uuid, event, scheduler};

use crate::SoulCrates;
use crate::game::{console, deliver, holograms, keys, wallet};
use crate::state::{Core, id};

/// Hands an online player what waits for it. Runs on the player's owner.
pub fn welcome(core: &Arc<Core>, ctx: &Ctx<'_>, player: Uuid) -> Result<()> {
    // One part that fails does not keep the others from the player.
    if let Err(e) = deliver::deliver(core, ctx, player, true) {
        soulshale_plugin::warn!("could not hand out a waiting prize: {e}");
    }
    catch_up(core, ctx, player)?;
    holograms::show(core, player)
}

/// Applies the keys that waited and copies the player's numbers for the placeholders.
pub fn catch_up(core: &Core, ctx: &Ctx<'_>, player: Uuid) -> Result<()> {
    if let Err(e) = keys::apply_waiting(core, ctx, player) {
        soulshale_plugin::warn!("could not apply waiting keys: {e}");
    }
    wallet::remember(core, ctx, player)
}

/// The data key that keeps a client's language over a plugin reload.
const LOCALE: &str = "locale";

/// Reads the language kept from before, when the client has not said it in this run.
pub fn restore_language(core: &Core, ctx: &Ctx<'_>, player: Uuid) {
    if core.readers.get(id(player)).is_some() {
        return;
    }
    match ctx.entity(player).get_data::<String>(LOCALE) {
        Ok(Some(locale)) => {
            core.readers.set(id(player), &locale);
        }
        Ok(None) => {}
        Err(e) => soulshale_plugin::debug!("could not read a player's language: {e}"),
    }
}

/// Registers the handlers.
pub fn register(load: &mut Load<SoulCrates, Concurrent>) -> Result<()> {
    // Sent as the player joins and on every change.
    load.on::<event::PlayerClientOptions>().handle(|this, _, e| {
        let (core, player, locale) = (Arc::clone(&this.core), e.player(), e.locale().to_owned());
        let changed = core.readers.set(id(player), &locale);
        // A moment later: at the join the player's data cannot be written yet.
        scheduler::run_on(Owner::of_entity(player), 1, move |ctx| {
            ctx.entity(player).put_data(LOCALE, locale)?;
            if changed { holograms::show(&core, player) } else { Ok(()) }
        })?;
        Ok(())
    })?;
    load.on::<event::PlayerJoin>().handle(|this, _, e| {
        let (core, player) = (Arc::clone(&this.core), e.player());
        // A moment later: the client has loaded the world and permissions are there.
        scheduler::run_on(Owner::of_entity(player), 20, move |ctx| welcome(&core, ctx, player))?;
        Ok(())
    })?;
    load.on::<event::PlayerRespawn>().handle(|this, _, e| {
        let (core, player) = (Arc::clone(&this.core), e.player());
        scheduler::run_on(Owner::of_entity(player), 10, move |ctx| {
            deliver::deliver(&core, ctx, player, true).map(drop)
        })?;
        Ok(())
    })?;
    load.on::<event::PlayerLeave>().handle(|this, ctx, e| {
        console::leave(&this.core, ctx, e.player());
        this.core.forget(e.player());
        Ok(())
    })?;
    load.on::<event::WorldLoad>().handle(|this, _, _| {
        // Crates of a world loaded later get their texts then.
        let core = Arc::clone(&this.core);
        scheduler::run_on(Owner::Global, 1, move |_| holograms::rebuild(&core))?;
        Ok(())
    })?;
    Ok(())
}
