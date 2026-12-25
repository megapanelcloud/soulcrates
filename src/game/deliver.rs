//! Handing out owed prizes, and telling about them.

use std::sync::Arc;

use soulshale_plugin::abi::players::sound_source;
use soulshale_plugin::prelude::*;
use soulshale_plugin::{ItemStack, Player, Text, Uuid};

use crate::catalog::{Catalog, Edition};
use crate::game::{console, open, wallet};
use crate::logic::pending::{Pending, Won};
use crate::logic::rarity;
use crate::logic::text::{escape, strip};
use crate::placeholders::shown;
use crate::state::Core;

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
/// in the same step; commands follow once they are safe to run.
pub fn deliver(core: &Arc<Core>, ctx: &Ctx<'_>, player: Uuid, tell_waiting: bool) -> Result<Outcome> {
    let due = wallet::due(ctx, player)?;
    let pending = wallet::pending(ctx, player)?;
    if due.is_none() && pending.is_none() {
        return Ok(Outcome::Nothing);
    }
    if !wallet::alive(ctx, player) {
        return Ok(Outcome::Waiting);
    }
    if let Some(due) = due {
        wallet::set_due(ctx, player, None)?;
        console::send(core, ctx, player, due.won)?;
    }
    let Some(mut owed) = pending else {
        return Ok(Outcome::Done);
    };
    let catalog = core.catalog();
    let lang = &core.edition(&catalog, player).lang;
    let waiting = |left: usize| {
        let text = lang.message(player, "prize-left", &[("stacks", &left.to_string())]);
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
        let prize = owed.crate_id.clone();
        console::send(core, ctx, player, vec![Won { prize, commands, ..Won::default() }])?;
    }
    if first {
        celebrate(core, ctx, &catalog, player, &pending)?;
    }
    if owed.stacks() > 0 {
        waiting(owed.stacks())?;
        return Ok(Outcome::Waiting);
    }
    if !first {
        Player::new(player).send(lang.message(player, "claimed", &[]))?;
    }
    Ok(Outcome::Done)
}

fn rarity_tag(edition: &Edition, won: &Won) -> String {
    rarity::find(&edition.rarities, &won.rarity)
        .map(|r| format!("<{0}>{1}</{0}>", r.color, r.name))
        .unwrap_or_default()
}

/// A won prize's name as the reader has it; as stored if the files no longer have it.
#[must_use]
pub fn prize_name(edition: &Edition, crate_id: &str, won: &Won) -> String {
    let prize = edition.find(crate_id).and_then(|def| def.prize(&won.prize));
    prize.map_or_else(|| won.name.clone(), |prize| open::display_name(edition, prize))
}

fn crate_name<'a>(edition: &'a Edition, pending: &'a Pending) -> &'a str {
    edition.find(&pending.crate_id).map_or(&pending.crate_name, |def| &def.name)
}

/// The best of the won prizes, by rarity.
fn best<'a>(catalog: &Catalog, pending: &'a Pending) -> Option<&'a Won> {
    pending.won.iter().max_by_key(|w| rarity::rank(&catalog.settings.rarities, &w.rarity))
}

fn celebrate(core: &Core, ctx: &Ctx<'_>, catalog: &Catalog, player: Uuid, pending: &Pending) -> Result<()> {
    let Some(best) = best(catalog, pending) else {
        return Ok(());
    };
    let edition = core.edition(catalog, player);
    let lang = &edition.lang;
    let crate_name = crate_name(edition, pending);
    let name = |won: &Won| prize_name(edition, &pending.crate_id, won);
    let subject = Player::new(player);
    let title = lang.text(player, "win-title", &[("prize", &name(best))]);
    let subtitle = lang.text(player, "win-subtitle", &[("rarity", &rarity_tag(edition, best))]);
    subject.title(&title, &subtitle, 5, 40, 10)?;
    if let Some(r) = rarity::find(&catalog.settings.rarities, &best.rarity) {
        sound(ctx, catalog, player, &r.sound, 1.0);
    }
    if catalog.settings.particles {
        particles(ctx, catalog, player, best)?;
    }
    if let [only] = pending.won.as_slice() {
        subject.send(lang.message(player, "won", &[("prize", &name(only)), ("crate", crate_name)]))?;
    } else {
        let count = pending.won.len().to_string();
        subject.send(lang.message(player, "won-many", &[("count", &count), ("crate", crate_name)]))?;
        for (won, times) in grouped(&pending.won) {
            let times = times.to_string();
            subject.send(lang.text(player, "won-line", &[("prize", &name(won)), ("count", &times)]))?;
        }
    }
    if catalog.settings.announce {
        announce(core, catalog, player, pending)?;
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

/// Tells everybody about the wins worth it, each in their own language.
fn announce(core: &Core, catalog: &Catalog, winner: Uuid, pending: &Pending) -> Result<()> {
    let player = escape(&Player::new(winner).name()?);
    let readers = Player::online()?;
    for (won, _) in grouped(&pending.won).into_iter().filter(|(w, _)| w.announce) {
        let text = |edition: &Edition| {
            let values = [
                ("player", player.as_str()),
                ("prize", &prize_name(edition, &pending.crate_id, won)),
                ("crate", crate_name(edition, pending)),
                ("rarity", &rarity_tag(edition, won)),
            ];
            let prefix = edition.lang.raw("prefix", &[]);
            shown(Some(winner), format!("{prefix}{}", edition.lang.raw("announce", &values)))
        };
        // Built once per language, not once per reader.
        let texts: Vec<Text> =
            (0..catalog.editions()).map(|i| Text::mini(&text(catalog.edition(i)))).collect();
        for reader in &readers {
            if let Some(text) = texts.get(core.language(catalog, reader.uuid())) {
                // Somebody who just left misses it.
                if let Err(e) = reader.send(text.clone()) {
                    soulshale_plugin::debug!("could not announce a win: {e}");
                }
            }
        }
        soulshale_plugin::info!("{}", strip(&text(catalog.default_edition())));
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
