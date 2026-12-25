//! Running the plugin: opening for others, the crate list and reloading.

use std::sync::Arc;

use soulshale_plugin::prelude::*;
use soulshale_plugin::{Invocation, Player, scheduler};

use super::player::found;
use super::{Node, Replier, crate_arg, literal, name_arg};
use crate::SoulCrates;
use crate::catalog::Catalog;
use crate::events::players;
use crate::game::open::{self, Via};
use crate::game::{check, holograms};
use crate::logic::text::escape;
use crate::menus;

fn force_open(this: &SoulCrates, _: &Ctx<'_>, inv: &Invocation<'_>) -> Result<i32> {
    let to = Replier::of(inv);
    let Some(def) = found(&this.core, inv)? else {
        return Ok(0);
    };
    let name = inv.string("player").unwrap_or_default();
    let Ok(player) = Player::find(name) else {
        to.say(&this.core, "unknown-player", &[("player", &escape(name))])?;
        return Ok(0);
    };
    open::request(&this.core, player.uuid(), &def.id, Via::Free)?;
    Ok(1)
}

fn list(this: &SoulCrates, _: &Ctx<'_>, inv: &Invocation<'_>) -> Result<i32> {
    let to = Replier::of(inv);
    let catalog = this.core.catalog();
    let spots = this.core.data().spots.clone();
    let edition = to.edition(&this.core, &catalog);
    to.say(&this.core, "list-header", &[])?;
    for def in &edition.crates {
        let prizes = def.prizes.len().to_string();
        let blocks = spots.iter().filter(|s| s.crate_id == def.id).count().to_string();
        let kind = format!("{:?}", def.animation).to_lowercase();
        let values = [
            ("id", def.id.as_str()),
            ("crate", &def.name),
            ("type", &kind),
            ("prizes", &prizes),
            ("blocks", &blocks),
        ];
        to.line(&edition.lang.raw("list-line", &values))?;
    }
    Ok(1)
}

/// Reads the files again, closes the menus and puts the holograms up anew.
fn reload(this: &SoulCrates, ctx: &Ctx<'_>, inv: &Invocation<'_>) -> Result<i32> {
    let to = Replier::of(inv);
    let mut problems = Vec::new();
    let catalog = Catalog::read(&this.core.storage, &mut problems);
    problems.extend(check::items(&catalog));
    for problem in &problems {
        soulshale_plugin::warn!("{problem}");
    }
    let crates = catalog.crates.len().to_string();
    this.core.replace(catalog);
    // A spin that runs shows a prize already owed: it may finish.
    menus::close_all(&this.core, ctx, false);
    let core = Arc::clone(&this.core);
    scheduler::run_on(Owner::Global, 0, move |_| holograms::rebuild(&core))?;
    // New crates need their placeholder values, and keys may have waited for them.
    for player in Player::online()? {
        let (core, player) = (Arc::clone(&this.core), player.uuid());
        scheduler::run_on(Owner::of_entity(player), 0, move |ctx| players::catch_up(&core, ctx, player))?;
    }
    to.say(&this.core, "reloaded", &[("crates", &crates)])?;
    if !problems.is_empty() {
        to.say(&this.core, "reload-problems", &[("count", &problems.len().to_string())])?;
    }
    Ok(1)
}

/// Adds the admin commands to `/crates`.
pub fn add(root: Node) -> Node {
    root.then(
        literal("forceopen")
            .requires("soulcrates.forceopen")
            .then(crate_arg().then(name_arg().executes(force_open))),
    )
    .then(literal("list").requires("soulcrates.list").executes(list))
    .then(literal("reload").requires("soulcrates.reload").executes(reload))
}
