//! Crate blocks: clicking them, and keeping them where they are.

use std::sync::Arc;

use soulshale_plugin::abi::events::interact;
use soulshale_plugin::abi::game_mode;
use soulshale_plugin::abi::players::player_flag;
use soulshale_plugin::abi::{face, hand};
use soulshale_plugin::event::InteractEvent;
use soulshale_plugin::prelude::*;
use soulshale_plugin::{BlockPos, Concurrent, Player, Uuid, WorldHandle, event, scheduler};

use crate::SoulCrates;
use crate::game::holograms;
use crate::game::open::{self, Via};
use crate::logic::spot::Spot;
use crate::menus::{self, Kind};
use crate::state::Core;
use crate::storage::DataFile;

fn spot(core: &Core, world: WorldHandle, pos: BlockPos) -> Option<Spot> {
    core.spot_at(world, (pos.x, pos.y, pos.z))
}

/// Whether an admin is about to remove a crate: creative and sneaking, with the permission.
fn removing(ctx: &Ctx<'_>, player: Uuid) -> Result<bool> {
    let subject = Player::new(player);
    Ok(subject.info()?.game_mode == game_mode::CREATIVE
        && ctx.player(player).state()?.flags & player_flag::SNEAKING != 0
        && subject.has_permission("soulcrates.set")?)
}

fn preview(core: &Arc<Core>, player: Uuid, crate_id: &str) -> Result<()> {
    // Holding the button sends the click again and again.
    if matches!(menus::session(core, player).map(|s| s.kind), Some(Kind::Preview { .. } | Kind::Spin)) {
        return Ok(());
    }
    let catalog = core.catalog();
    if !Player::new(player).has_permission("soulcrates.preview")? {
        let text = core.edition(&catalog, player).lang.message(player, "no-permission", &[]);
        return Player::new(player).send(text);
    }
    let core = Arc::clone(core);
    let crate_id = crate_id.to_owned();
    scheduler::run_on(Owner::of_entity(player), 0, move |ctx| {
        menus::preview::show(&core, ctx, player, &crate_id, 0)
    })?;
    Ok(())
}

fn interact(core: &Arc<Core>, ctx: &Ctx<'_>, e: &mut InteractEvent<'_>) -> Result<()> {
    let left = e.action() == interact::LEFT_CLICK_BLOCK;
    if !left && e.action() != interact::USE_ON_BLOCK {
        return Ok(());
    }
    let Some(spot) = spot(core, e.world(), e.pos()) else {
        return Ok(());
    };
    let player = e.player();
    if left && removing(ctx, player)? {
        return Ok(());
    }
    // Neither the block (a chest would open) nor the item in hand (it would be placed) acts.
    e.cancel();
    if e.hand() != hand::MAIN {
        return Ok(());
    }
    if left {
        preview(core, player, &spot.crate_id)
    } else {
        open::request(core, player, &spot.crate_id, Via::Block(e.pos()))
    }
}

fn broken(core: &Arc<Core>, ctx: &Ctx<'_>, player: Uuid, world: WorldHandle, pos: BlockPos) -> Result<bool> {
    let Some(found) = spot(core, world, pos) else {
        return Ok(true);
    };
    let catalog = core.catalog();
    let subject = Player::new(player);
    if !removing(ctx, player)? {
        let lang = &core.edition(&catalog, player).lang;
        subject.send(lang.message(player, "protected", &[]))?;
        return Ok(false);
    }
    core.data().spots.retain(|s| *s != found);
    core.save(DataFile::Locations);
    subject.send(core.edition(&catalog, player).lang.message(player, "unset-done", &[]))?;
    let core = Arc::clone(core);
    scheduler::run_on(Owner::Global, 0, move |_| holograms::rebuild(&core))?;
    Ok(true)
}

/// The blocks a piston would move or break, including what a sticky one pulls.
fn pushed(e: &event::PistonEvent<'_>) -> Vec<BlockPos> {
    let mut blocks: Vec<BlockPos> = e.moved().iter().chain(e.broken()).copied().collect();
    if !e.extending() {
        let (x, y, z) = match e.facing() {
            face::DOWN => (0, -1, 0),
            face::UP => (0, 1, 0),
            face::NORTH => (0, 0, -1),
            face::SOUTH => (0, 0, 1),
            face::WEST => (-1, 0, 0),
            _ => (1, 0, 0),
        };
        let from = e.pos();
        blocks.push(BlockPos { x: from.x + 2 * x, y: from.y + 2 * y, z: from.z + 2 * z });
    }
    blocks
}

/// Registers the handlers.
pub fn register(load: &mut Load<SoulCrates, Concurrent>) -> Result<()> {
    load.on::<event::PlayerInteract>().handle(|this, ctx, e| interact(&this.core, ctx, e))?;
    load.on::<event::BlockBreak>().handle(|this, ctx, e| {
        if !broken(&this.core, ctx, e.player(), e.world(), e.pos())? {
            e.cancel();
        }
        Ok(())
    })?;
    load.on::<event::EntityExplode>().handle(|this, _, e| {
        let world = e.world();
        let crates: Vec<bool> = e.blocks().iter().map(|p| spot(&this.core, world, *p).is_some()).collect();
        for (destroy, is_crate) in e.destroy().iter_mut().zip(crates) {
            if is_crate {
                *destroy = 0;
            }
        }
        Ok(())
    })?;
    load.on::<event::BlockPiston>().handle(|this, _, e| {
        if pushed(e).iter().any(|p| spot(&this.core, e.world(), *p).is_some()) {
            e.cancel();
        }
        Ok(())
    })?;
    // Water and lava would wash away a skull or a button that is a crate.
    load.on::<event::BlockFluidFlow>().handle(|this, _, e| {
        if spot(&this.core, e.world(), e.pos()).is_some() {
            e.cancel();
        }
        Ok(())
    })?;
    // So would a lost support.
    load.on::<event::BlockDestroy>().handle(|this, _, e| {
        if spot(&this.core, e.world(), e.pos()).is_some() {
            e.cancel();
        }
        Ok(())
    })?;
    load.on::<event::EntityChangeBlock>().handle(|this, _, e| {
        if spot(&this.core, e.world(), e.pos()).is_some() {
            e.cancel();
        }
        Ok(())
    })?;
    Ok(())
}
