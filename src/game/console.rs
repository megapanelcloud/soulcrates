//! The console commands of prizes. A command cannot be taken back, so it runs only once the
//! player's file holds that the key is gone and the command was taken: a crash never runs it
//! twice. One that is still waiting when the player leaves or the plugin stops goes back into
//! the player's data.

use std::collections::HashMap;
use std::sync::Arc;

use soulshale_plugin::prelude::*;
use soulshale_plugin::{Uuid, raw, scheduler, server_commands};

use crate::game::{disk, keys, wallet};
use crate::logic::flights::next_mark;
use crate::logic::pending::{Pending, Won};
use crate::logic::text;
use crate::state::{Core, id, lock};

/// Runs the commands of these prizes as soon as that is safe. Runs on the player's owner, in
/// the step that struck them off what is owed.
pub fn send(core: &Arc<Core>, ctx: &Ctx<'_>, player: Uuid, won: Vec<Won>) -> Result<()> {
    let mark = next_mark(wallet::ran(ctx, player)?, keys::now());
    wallet::set_ran(ctx, player, mark)?;
    lock(&core.commands).add(id(player), mark, won);
    // Without it the next save of the server is waited for.
    if let Err(e) = raw::players::save_live(ctx, player) {
        soulshale_plugin::warn!("could not save a player before prize commands: {e}");
    }
    let core = Arc::clone(core);
    disk::once_it_holds(id(player), "ran", mark, move || {
        // A player who left meanwhile drops the task; the leave has kept the commands.
        scheduler::run_on(Owner::of_entity(player), 0, move |ctx| run(&core, ctx, player, mark))?;
        Ok(())
    })
}

fn run(core: &Core, ctx: &Ctx<'_>, player: Uuid, mark: i64) -> Result<()> {
    let Some(won) = lock(&core.commands).take(id(player), mark) else {
        return Ok(());
    };
    // Nothing for the dead: what a command gives them would be lost. The respawn runs it.
    if !wallet::alive(ctx, player) {
        return keep(ctx, player, won);
    }
    // The id of a prize here is that of its crate: an opening pools its commands.
    for prize in &won {
        for command in &prize.commands {
            check_known(&prize.prize, command);
            // One that fails does not keep the others from the player.
            if let Err(e) = soulshale_plugin::run_console(command) {
                soulshale_plugin::warn!("a prize command of crate {} failed: {command}: {e}", prize.prize);
            }
        }
    }
    Ok(())
}

/// The server only logs a command it does not know, not which crate it came from.
fn check_known(crate_id: &str, command: &str) {
    let name = text::command_name(command);
    match server_commands() {
        Ok(known) if !known.iter().any(|c| c.name == name) => soulshale_plugin::warn!(
            "crate {crate_id}: the server has no command `{name}`, check its prize commands: {command}"
        ),
        _ => {}
    }
}

/// Puts commands that did not run back into the player's data.
fn keep(ctx: &Ctx<'_>, player: Uuid, won: Vec<Won>) -> Result<()> {
    let mut due = wallet::due(ctx, player)?.unwrap_or_else(Pending::default);
    due.won.extend(won);
    wallet::set_due(ctx, player, Some(&due))
}

fn keep_or_tell(ctx: &Ctx<'_>, player: Uuid, won: Vec<Won>) {
    let commands: Vec<String> = won.iter().flat_map(|w| w.commands.clone()).collect();
    if let Err(e) = keep(ctx, player, won) {
        soulshale_plugin::warn!(
            "prize commands of {} are lost: {commands:?}: {e}",
            text::uuid(player.to_u128())
        );
    }
}

/// The player leaves: what still waits runs after the next join.
pub fn leave(core: &Core, ctx: &Ctx<'_>, player: Uuid) {
    let waiting = lock(&core.commands).take_all(id(player));
    if !waiting.is_empty() {
        keep_or_tell(ctx, player, waiting.into_iter().flatten().collect());
    }
}

/// At a stop or reload: what still waits runs after the next start or join.
pub fn close(core: &Core, ctx: &Ctx<'_>) {
    let mut players: HashMap<u128, Vec<Won>> = HashMap::new();
    for (player, won) in lock(&core.commands).drain() {
        players.entry(player).or_default().extend(won);
    }
    for (player, won) in players {
        keep_or_tell(ctx, Uuid::from_u128(player), won);
    }
}
