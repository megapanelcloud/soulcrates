//! Joining, respawning and leaving: owed prizes and waiting keys arrive here.

use std::sync::Arc;

use soulshale_plugin::prelude::*;
use soulshale_plugin::{Concurrent, Uuid, event, scheduler};

use crate::SoulCrates;
use crate::game::{deliver, holograms, keys, wallet};
use crate::state::{Core, id, lock};

/// Hands an online player what waits for it. Runs on the player's owner.
pub fn welcome(core: &Core, ctx: &Ctx<'_>, player: Uuid) -> Result<()> {
    deliver::deliver(core, ctx, player, true)?;
    keys::apply_waiting(core, ctx, player)?;
    wallet::remember(core, ctx, player)?;
    holograms::show(core, player)
}

/// Registers the handlers.
pub fn register(load: &mut Load<SoulCrates, Concurrent>) -> Result<()> {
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
    load.on::<event::PlayerLeave>().handle(|this, _, e| {
        lock(&this.core.sessions).remove(&id(e.player()));
        lock(&this.core.stats).remove(&id(e.player()));
        lock(&this.core.quick).remove(&id(e.player()));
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
