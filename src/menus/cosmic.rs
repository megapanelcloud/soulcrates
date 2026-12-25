//! The cosmic crate: pick boxes, confirm, watch them open. Keys are only taken on confirming.

use std::sync::Arc;

use soulshale_plugin::prelude::*;
use soulshale_plugin::{ItemStack, Uuid};

use super::animation::{Painter, play};
use super::{Kind, Press};
use crate::catalog::Edition;
use crate::game::open::{self, Request, Via};
use crate::game::{deliver, items};
use crate::logic::anim::cosmic_reveal;
use crate::logic::pending::Pending;
use crate::logic::spec::{CrateDef, ItemSpec};
use crate::state::Core;

const BOXES: u32 = 27;
const CONFIRM: u32 = 31;
const CLOSE: u32 = 35;

/// The state of the picking menu.
#[derive(Clone, Debug)]
pub struct Picking {
    /// The crate.
    pub crate_id: String,
    /// From where it was opened, for the choice of keys.
    pub via: Via,
    /// The picked boxes in the order picked.
    pub picked: Vec<u32>,
}

/// The number of boxes to pick.
fn picks(def: &CrateDef) -> u32 {
    def.picks.min(BOXES)
}

fn mystery(viewer: Uuid, edition: &Edition) -> Result<ItemStack> {
    let lang = &edition.lang;
    items::icon(
        viewer,
        &ItemSpec::new("minecraft:ender_chest"),
        &lang.raw("cosmic-box", &[]),
        &[lang.raw("cosmic-box-lore", &[])],
    )
}

fn chosen(viewer: Uuid, edition: &Edition, number: usize) -> Result<ItemStack> {
    let lang = &edition.lang;
    let spec = ItemSpec {
        amount: u32::try_from(number).unwrap_or(1),
        ..ItemSpec::new("minecraft:lime_stained_glass")
    };
    items::icon(
        viewer,
        &spec,
        &lang.raw("cosmic-picked", &[("number", &number.to_string())]),
        &[lang.raw("cosmic-picked-lore", &[])],
    )
}

/// The confirm button, or what is still missing.
fn confirm(viewer: Uuid, edition: &Edition, def: &CrateDef, picked: usize) -> Result<ItemStack> {
    let lang = &edition.lang;
    let left = (picks(def) as usize).saturating_sub(picked);
    if left > 0 {
        let name = lang.raw("cosmic-waiting", &[("left", &left.to_string())]);
        return items::icon(viewer, &ItemSpec::new("minecraft:clock"), &name, &[]);
    }
    let name = lang.raw("cosmic-confirm", &[("picks", &picks(def).to_string())]);
    let lore = lang.raw("cosmic-confirm-lore", &[("need", &def.keys_per_open.to_string())]);
    let mut spec = ItemSpec::new("minecraft:nether_star");
    spec.glint = true;
    items::icon(viewer, &spec, &name, &[lore])
}

/// Opens the picking menu for a player who has the keys.
pub fn pick(core: &Arc<Core>, ctx: &Ctx<'_>, player: Uuid, def: &CrateDef, via: Via) -> Result<()> {
    let catalog = core.catalog();
    let (_, have) = open::keys_for(core, ctx, player, def, via)?;
    if have < def.keys_per_open {
        return open::lacking(core, ctx, player, def, def.keys_per_open, have);
    }
    let edition = core.edition(&catalog, player);
    let title = edition.lang.text(player, "cosmic-title", &[("picks", &picks(def).to_string())]);
    let mut menu = Menu::chest(4, title);
    for slot in 0..BOXES {
        menu = menu.set(slot, mystery(player, edition)?);
    }
    for slot in BOXES..36 {
        menu = menu.set(slot, items::pane("minecraft:black_stained_glass_pane")?);
    }
    menu = menu.set(CONFIRM, confirm(player, edition, def, 0)?);
    let close = edition.lang.raw("menu-close", &[]);
    menu = menu.set(CLOSE, items::icon(player, &ItemSpec::new("minecraft:barrier"), &close, &[])?);
    let picking = Picking { crate_id: def.id.clone(), via, picked: Vec::new() };
    super::open(core, ctx, player, &menu, Kind::Picking(picking))?;
    Ok(())
}

/// A click in the picking menu.
pub fn click(
    core: &Arc<Core>,
    ctx: &Ctx<'_>,
    player: Uuid,
    serial: u64,
    picking: &Picking,
    press: Press,
) -> Result<()> {
    let catalog = core.catalog();
    let Some(def) = catalog.find(&picking.crate_id).cloned() else {
        return ctx.player(player).close_menu();
    };
    // The click was queued with an older state; the newest one counts.
    let Some(Kind::Picking(mut now)) = super::session(core, player).map(|s| s.kind) else {
        return Ok(());
    };
    let edition = core.edition(&catalog, player);
    let sound = |pitch| deliver::sound(ctx, &catalog, player, "minecraft:ui.button.click", pitch);
    if press.slot == CLOSE {
        sound(1.0);
        return ctx.player(player).close_menu();
    }
    if press.slot == CONFIRM {
        if now.picked.len() < picks(&def) as usize {
            return Ok(());
        }
        sound(1.0);
        return confirmed(core, ctx, player, &def, &now);
    }
    if press.slot >= BOXES {
        return Ok(());
    }
    if let Some(at) = now.picked.iter().position(|s| *s == press.slot) {
        now.picked.remove(at);
        sound(0.8);
        super::set(core, ctx, player, serial, press.slot, &mystery(player, edition)?)?;
    } else if now.picked.len() < picks(&def) as usize {
        now.picked.push(press.slot);
        sound(1.4);
    } else {
        return Ok(());
    }
    for (number, slot) in (1..).zip(&now.picked) {
        super::set(core, ctx, player, serial, *slot, &chosen(player, edition, number)?)?;
    }
    let button = confirm(player, edition, &def, now.picked.len())?;
    super::set(core, ctx, player, serial, CONFIRM, &button)?;
    super::update(core, player, serial, Kind::Picking(now));
    Ok(())
}

fn confirmed(
    core: &Arc<Core>,
    ctx: &Ctx<'_>,
    player: Uuid,
    def: &Arc<CrateDef>,
    picking: &Picking,
) -> Result<()> {
    let catalog = core.catalog();
    if !open::ready(core, ctx, player, &catalog)? {
        return Ok(());
    }
    let request = Request { via: picking.via, draws: picks(def), openings: 1 };
    let Some(pending) = open::perform(core, ctx, player, def, request)? else {
        return ctx.player(player).close_menu();
    };
    reveal(core, ctx, player, def, &pending, &picking.picked)
}

fn reveal(
    core: &Arc<Core>,
    ctx: &Ctx<'_>,
    player: Uuid,
    def: &Arc<CrateDef>,
    pending: &Pending,
    picked: &[u32],
) -> Result<()> {
    let won: Vec<usize> =
        pending.won.iter().filter_map(|w| def.prizes.iter().position(|p| p.id == w.prize)).collect();
    let timeline = core.random(|rng| cosmic_reveal(picked, &won, rng));
    let painter = Painter::new(core, player, def, pending);
    play(core, ctx, player, painter, timeline)
}

/// Reveals an opening without picking: the boxes are chosen for the player.
pub fn reveal_free(
    core: &Arc<Core>,
    ctx: &Ctx<'_>,
    player: Uuid,
    def: &CrateDef,
    pending: &Pending,
) -> Result<()> {
    let Some(def) = core.catalog().find(&def.id).cloned() else {
        return Ok(());
    };
    let count = u32::try_from(pending.won.len()).unwrap_or(1).min(BOXES);
    let first = 13u32.saturating_sub(count / 2);
    let picked: Vec<u32> = (first..first + count).collect();
    reveal(core, ctx, player, &def, pending, &picked)
}
