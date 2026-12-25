//! Making a block a crate and back.

use std::sync::Arc;

use soulshale_plugin::prelude::*;
use soulshale_plugin::{Invocation, scheduler};

use super::player::found;
use super::{Node, Replier, crate_arg, literal};
use crate::SoulCrates;
use crate::game::{holograms, worlds};
use crate::logic::spot::Spot;
use crate::state::Core;
use crate::storage::DataFile;

fn changed(core: &Arc<Core>) -> Result<()> {
    core.save(DataFile::Locations);
    let core = Arc::clone(core);
    scheduler::run_on(Owner::Global, 0, move |_| holograms::rebuild(&core))?;
    Ok(())
}

/// A block as the file names it: the world's key and the position.
type Place = (String, (i32, i32, i32));

/// The block the player looks at, as the file names it. Tells the player when there is none.
fn target(this: &SoulCrates, ctx: &Ctx<'_>, inv: &Invocation<'_>) -> Result<Option<Place>> {
    let player = inv.player()?.uuid();
    let Some((world, pos)) = worlds::looked_at(ctx, player)? else {
        Replier::of(inv).say(&this.core, "set-no-block", &[])?;
        return Ok(None);
    };
    Ok(Some((worlds::key(world)?, (pos.x, pos.y, pos.z))))
}

fn set(this: &SoulCrates, ctx: &Ctx<'_>, inv: &Invocation<'_>) -> Result<i32> {
    let to = Replier::of(inv);
    let Some(def) = found(&this.core, inv)? else {
        return Ok(0);
    };
    let Some((world, pos)) = target(this, ctx, inv)? else {
        return Ok(0);
    };
    let added = {
        let mut data = this.core.data();
        let free = !data.spots.iter().any(|s| s.world == world && s.pos == pos);
        if free {
            data.spots.push(Spot { crate_id: def.id.clone(), world, pos });
        }
        free
    };
    if !added {
        to.say(&this.core, "set-taken", &[])?;
        return Ok(0);
    }
    changed(&this.core)?;
    let catalog = this.core.catalog();
    let name = &to.edition(&this.core, &catalog).crate_of(&def).name;
    to.say(&this.core, "set-done", &[("crate", name)])?;
    Ok(1)
}

fn unset(this: &SoulCrates, ctx: &Ctx<'_>, inv: &Invocation<'_>) -> Result<i32> {
    let to = Replier::of(inv);
    let Some((world, pos)) = target(this, ctx, inv)? else {
        return Ok(0);
    };
    let removed = {
        let mut data = this.core.data();
        let before = data.spots.len();
        data.spots.retain(|s| !(s.world == world && s.pos == pos));
        data.spots.len() < before
    };
    if !removed {
        to.say(&this.core, "unset-none", &[])?;
        return Ok(0);
    }
    changed(&this.core)?;
    to.say(&this.core, "unset-done", &[])?;
    Ok(1)
}

/// Adds `set` and `unset` to `/crates`.
pub fn add(root: Node) -> Node {
    root.then(literal("set").requires("soulcrates.set").then(crate_arg().executes(set)))
        .then(literal("unset").requires("soulcrates.set").executes(unset))
}
