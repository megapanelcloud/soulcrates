//! Handing out owed prizes, and telling about them.

use soulshale_plugin::abi::players::sound_source;
use soulshale_plugin::prelude::*;
use soulshale_plugin::{ItemStack, Player, Uuid, raw};

use crate::game::wallet;
use crate::logic::pending::{Pending, Won};
use crate::logic::rarity;
use crate::logic::text::escape;
use crate::state::{Catalog, Core};

/// What became of the owed prizes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Nothing was owed.
    Nothing,
    /// Handed out.
    Done,
    /// Still owed: the player is dead or lacks room.
    Waiting,
}

/// Plays a sound at the player, for it alone.
pub fn sound(ctx: &Ctx<'_>, catalog: &Catalog, player: Uuid, name: &str, pitch: f32) {
    if !catalog.settings.sounds {
        return;
    }
    let played = ctx
        .entity(player)
        .location()
        .and_then(|at| Player::new(player).sound(name, sound_source::MASTER, at.pos, 0.8, pitch));
    if let Err(e) = played {
        soulshale_plugin::debug!("no sound {name}: {e}");
    }
}

/// Writes down what is still owed.
fn record(ctx: &Ctx<'_>, player: Uuid, owed: &Pending) -> Result<()> {
    wallet::set_pending(ctx, player, (owed.stacks() > 0).then_some(owed))
}

/// Gives as many of the owed stacks as fit. Stacks of a kind fill up one slot, so this asks for
/// the room again until none is left. Each batch is struck off in the same step before it is
/// given.
fn give_what_fits(ctx: &Ctx<'_>, player: Uuid, owed: &mut Pending) -> Result<()> {
    loop {
        let batch = owed.take_stacks(wallet::free_slots(ctx, player)?);
        if batch.is_empty() {
            return Ok(());
        }
        record(ctx, player, owed)?;
        for nbt in &batch {
            match ItemStack::from_nbt(nbt) {
                Ok(stack) => ctx.player(player).give(&stack)?,
                Err(e) => soulshale_plugin::error!("a prize of {} cannot be read: {e}", owed.crate_id),
            }
        }
    }
}

/// Hands out what the player is owed, as far as it fits. Items and the record of them change
/// in the same step.
pub fn deliver(core: &Core, ctx: &Ctx<'_>, player: Uuid, tell_waiting: bool) -> Result<Outcome> {
    let Some(mut owed) = wallet::pending(ctx, player)? else {
        return Ok(Outcome::Nothing);
    };
    if !wallet::alive(ctx, player) {
        return Ok(Outcome::Waiting);
    }
    let catalog = core.catalog();
    let waiting = |left: usize| {
        let text = catalog.lang.message(player, "prize-left", &[("stacks", &left.to_string())]);
        if tell_waiting { Player::new(player).send(text) } else { Ok(()) }
    };
    if owed.stacks() > 0 && wallet::free_slots(ctx, player)? == 0 {
        waiting(owed.stacks())?;
        return Ok(Outcome::Waiting);
    }
    let first = !owed.told;
    let pending = owed.clone();
    let commands = owed.take_commands();
    record(ctx, player, &owed)?;
    give_what_fits(ctx, player, &mut owed)?;
    if !commands.is_empty() {
        // Saved first: a crash now loses a command at worst, and never runs one twice.
        if let Err(e) = raw::players::save_live(ctx, player) {
            soulshale_plugin::warn!("could not save a player before prize commands: {e}");
        }
        for command in &commands {
            // One that fails keeps neither the others nor the news of the win from the player.
            if let Err(e) = soulshale_plugin::run_console(command) {
                soulshale_plugin::warn!("a prize command of {} failed: {command}: {e}", owed.crate_id);
            }
        }
    }
    if first {
        celebrate(ctx, &catalog, player, &pending)?;
    }
    if owed.stacks() > 0 {
        waiting(owed.stacks())?;
        return Ok(Outcome::Waiting);
    }
    if !first {
        Player::new(player).send(catalog.lang.message(player, "claimed", &[]))?;
    }
    Ok(Outcome::Done)
}

fn rarity_tag(catalog: &Catalog, won: &Won) -> String {
    rarity::find(&catalog.settings.rarities, &won.rarity)
        .map(|r| format!("<{0}>{1}</{0}>", r.color, r.name))
        .unwrap_or_default()
}

/// The best of the won prizes, by rarity.
fn best<'a>(catalog: &Catalog, pending: &'a Pending) -> Option<&'a Won> {
    pending.won.iter().max_by_key(|w| rarity::rank(&catalog.settings.rarities, &w.rarity))
}

fn celebrate(ctx: &Ctx<'_>, catalog: &Catalog, player: Uuid, pending: &Pending) -> Result<()> {
    let Some(best) = best(catalog, pending) else {
        return Ok(());
    };
    let lang = &catalog.lang;
    let crate_name = pending.crate_name.as_str();
    let subject = Player::new(player);
    let title = lang.text(player, "win-title", &[("prize", &best.name)]);
    let subtitle = lang.text(player, "win-subtitle", &[("rarity", &rarity_tag(catalog, best))]);
    subject.title(&title, &subtitle, 5, 40, 10)?;
    if let Some(r) = rarity::find(&catalog.settings.rarities, &best.rarity) {
        sound(ctx, catalog, player, &r.sound, 1.0);
    }
    if catalog.settings.particles {
        particles(ctx, catalog, player, best)?;
    }
    if let [only] = pending.won.as_slice() {
        subject.send(lang.message(player, "won", &[("prize", &only.name), ("crate", crate_name)]))?;
    } else {
        let count = pending.won.len().to_string();
        subject.send(lang.message(player, "won-many", &[("count", &count), ("crate", crate_name)]))?;
        for (won, times) in grouped(&pending.won) {
            let times = times.to_string();
            subject.send(lang.text(player, "won-line", &[("prize", &won.name), ("count", &times)]))?;
        }
    }
    if catalog.settings.announce {
        announce(catalog, player, pending)?;
    }
    Ok(())
}

/// Equal prizes counted, in the order first won.
fn grouped(won: &[Won]) -> Vec<(&Won, usize)> {
    let mut out: Vec<(&Won, usize)> = Vec::new();
    for w in won {
        match out.iter_mut().find(|(seen, _)| seen.prize == w.prize) {
            Some((_, count)) => *count += 1,
            None => out.push((w, 1)),
        }
    }
    out
}

fn announce(catalog: &Catalog, player: Uuid, pending: &Pending) -> Result<()> {
    let name = escape(&Player::new(player).name()?);
    for (won, _) in grouped(&pending.won).into_iter().filter(|(w, _)| w.announce) {
        let values = [
            ("player", name.as_str()),
            ("prize", won.name.as_str()),
            ("crate", pending.crate_name.as_str()),
            ("rarity", &rarity_tag(catalog, won)),
        ];
        soulshale_plugin::server::broadcast(catalog.lang.message(player, "announce", &values))?;
    }
    Ok(())
}

fn particles(ctx: &Ctx<'_>, catalog: &Catalog, player: Uuid, best: &Won) -> Result<()> {
    let rank = rarity::rank(&catalog.settings.rarities, &best.rarity);
    let top = catalog.settings.rarities.len().saturating_sub(1);
    let (particle, count) = if rank >= top {
        ("minecraft:totem_of_undying", 60)
    } else if best.announce {
        ("minecraft:end_rod", 30)
    } else {
        ("minecraft:happy_villager", 12)
    };
    let mut at = ctx.entity(player).location()?.pos;
    at.y += 1.2;
    let spread = soulshale_plugin::Vec3 { x: 0.6, y: 0.6, z: 0.6 };
    Player::new(player).particles(particle, at, spread, 0.1, count)
}
