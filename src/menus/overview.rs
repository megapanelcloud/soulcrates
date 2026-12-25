//! `/crates`: every crate with the player's keys.

use std::sync::Arc;

use soulshale_plugin::prelude::*;
use soulshale_plugin::{ItemStack, Player, Uuid};

use super::{Kind, Press, frame, preview};
use crate::catalog::Catalog;
use crate::game::open::{self, Via};
use crate::game::{deliver, items, wallet};
use crate::logic::spec::{CrateDef, ItemSpec};
use crate::state::Core;

/// Where each listed crate goes, and the rows the menu needs.
fn places(catalog: &Catalog) -> (Vec<(u32, Arc<CrateDef>)>, u32) {
    let listed = || catalog.crates.iter().filter(|c| c.listed);
    let mut placed: Vec<(u32, Arc<CrateDef>)> = Vec::new();
    let taken = |placed: &[(u32, Arc<CrateDef>)], slot| placed.iter().any(|(s, _)| *s == slot);
    for def in listed() {
        if let Some(slot) = def.slot.filter(|s| !taken(&placed, *s)) {
            placed.push((slot, Arc::clone(def)));
        }
    }
    // The others fill the inside of the frame.
    let mut inside = (1u32..5).flat_map(|row| (1u32..8).map(move |column| row * 9 + column));
    for def in listed() {
        if placed.iter().any(|(_, p)| p.id == def.id) {
            continue;
        }
        if let Some(slot) = inside.find(|s| !taken(&placed, *s)) {
            placed.push((slot, Arc::clone(def)));
        }
    }
    let last = placed.iter().map(|(s, _)| *s).max().unwrap_or(9);
    (placed, (last / 9 + 2).clamp(3, 6))
}

fn crate_icon(core: &Core, ctx: &Ctx<'_>, player: Uuid, def: &Arc<CrateDef>) -> Result<ItemStack> {
    let catalog = core.catalog();
    let edition = core.edition(&catalog, player);
    let (lang, def) = (&edition.lang, edition.crate_of(def));
    let balance = wallet::balance(ctx, player, &def.id)?;
    let physical = wallet::physical(core, ctx, player, &def.id)?;
    let opened = wallet::opened(ctx, player, &def.id)?;
    let mut lore = def.description.clone();
    lore.push(String::new());
    lore.push(lang.raw("menu-keys", &[("keys", &balance.to_string())]));
    lore.push(lang.raw("menu-keys-items", &[("keys", &physical.to_string())]));
    lore.push(lang.raw("menu-opened", &[("opened", &opened.to_string())]));
    lore.push(String::new());
    let need = def.keys_per_open;
    let enough = balance >= i64::from(need) || physical >= need;
    let action = if enough { "menu-open" } else { "menu-need-key" };
    lore.push(lang.raw(action, &[("need", &need.to_string())]));
    lore.push(lang.raw("menu-preview", &[]));
    items::icon(player, &def.icon, &def.name, &lore)
}

/// Opens the menu.
pub fn show(core: &Arc<Core>, ctx: &Ctx<'_>, player: Uuid) -> Result<()> {
    let catalog = core.catalog();
    let lang = &core.edition(&catalog, player).lang;
    let (placed, rows) = places(&catalog);
    let used: Vec<u32> = placed.iter().map(|(s, _)| *s).collect();
    let close = rows * 9 - 5;
    let mut menu = Menu::chest(rows, lang.text(player, "menu-title", &[]));
    menu = frame(menu, rows, &used)?;
    let mut crates = Vec::new();
    for (slot, def) in placed.into_iter().filter(|(s, _)| *s < rows * 9 && *s != close) {
        menu = menu.set(slot, crate_icon(core, ctx, player, &def)?);
        crates.push((slot, def.id.clone()));
    }
    if crates.is_empty() {
        let nothing = ItemSpec::new("minecraft:barrier");
        menu = menu.set(13, items::icon(player, &nothing, &lang.raw("menu-empty", &[]), &[])?);
    }
    let barrier = ItemSpec::new("minecraft:barrier");
    menu = menu.set(close, items::icon(player, &barrier, &lang.raw("menu-close", &[]), &[])?);
    crates.push((close, String::new()));
    super::open(core, ctx, player, &menu, Kind::Overview(crates))?;
    Ok(())
}

/// A click: left shows the prizes, right opens.
pub fn click(
    core: &Arc<Core>,
    ctx: &Ctx<'_>,
    player: Uuid,
    crates: &[(u32, String)],
    press: Press,
) -> Result<()> {
    let Some((_, crate_id)) = crates.iter().find(|(s, _)| *s == press.slot) else {
        return Ok(());
    };
    let catalog = core.catalog();
    deliver::sound(ctx, &catalog, player, "minecraft:ui.button.click", 1.0);
    if crate_id.is_empty() {
        return ctx.player(player).close_menu();
    }
    if !press.right {
        return preview::show(core, ctx, player, crate_id, 0);
    }
    let Some(def) = catalog.find(crate_id) else {
        return Ok(());
    };
    // Kept in the menu when there is nothing to open with.
    match open::keys_for(core, ctx, player, def, Via::Remote)? {
        (_, have) if have >= def.keys_per_open => open::open(core, ctx, player, crate_id, Via::Remote),
        (_, have) => {
            open::lacking(core, ctx, player, def, def.keys_per_open, have)?;
            Player::new(player).action_bar(core.edition(&catalog, player).lang.text(
                player,
                "menu-need-key",
                &[("need", &def.keys_per_open.to_string())],
            ))
        }
    }
}
