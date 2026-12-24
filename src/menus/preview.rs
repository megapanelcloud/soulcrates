//! Every prize of a crate with its real chance for this player.

use std::sync::Arc;

use soulshale_plugin::prelude::*;
use soulshale_plugin::{ItemStack, Uuid};

use super::{Kind, Press, frame, overview};
use crate::game::open::{self, Via};
use crate::game::{deliver, items};
use crate::logic::draw::{self, Entry};
use crate::logic::rarity;
use crate::logic::spec::{CrateDef, ItemSpec, Prize};
use crate::state::{Catalog, Core};

const PER_PAGE: usize = 28;
const BACK: u32 = 45;
const PREVIOUS: u32 = 48;
const OPEN: u32 = 49;
const NEXT: u32 = 50;
const CLOSE: u32 = 53;

/// The slot of the nth prize of a page: four rows of seven inside the frame.
fn slot_of(index: usize) -> u32 {
    let index = u32::try_from(index).unwrap_or(0);
    (index / 7 + 1) * 9 + index % 7 + 1
}

/// The lore of a prize: rarity, chance and what is left of it.
fn lore(catalog: &Catalog, prize: &Prize, entry: &Entry, chance: f64) -> Vec<String> {
    let lang = &catalog.lang;
    let mut lore: Vec<String> = Vec::new();
    if let Some(r) = rarity::find(&catalog.settings.rarities, &prize.rarity) {
        let tag = format!("<{0}>{1}</{0}>", r.color, r.name);
        lore.push(lang.raw("preview-rarity", &[("rarity", &tag)]));
    }
    lore.extend(prize.icon.lore.iter().cloned());
    lore.push(String::new());
    if entry.blocked {
        lore.push(lang.raw("preview-blocked", &[]));
    } else if entry.left == Some(0) {
        lore.push(lang.raw("preview-used-up", &[]));
    } else {
        lore.push(lang.raw("preview-chance", &[("chance", &draw::percent(chance))]));
        if let Some(left) = entry.left {
            let key = if prize.limit_player > 0 { "preview-limit-player" } else { "preview-limit-server" };
            lore.push(lang.raw(key, &[("left", &left.to_string())]));
        }
    }
    lore
}

fn button(viewer: Uuid, material: &str, name: &str, lore: &[String]) -> Result<ItemStack> {
    items::icon(viewer, &ItemSpec::new(material), name, lore)
}

/// The prizes from common to rare, the likely ones first.
fn order(catalog: &Catalog, def: &CrateDef) -> Vec<usize> {
    let rank =
        |i: &usize| def.prizes.get(*i).map_or(0, |p| rarity::rank(&catalog.settings.rarities, &p.rarity));
    let weight = |i: &usize| def.prizes.get(*i).map_or(0.0, |p| p.weight);
    let mut order: Vec<usize> = (0..def.prizes.len()).collect();
    order.sort_by(|a, b| rank(a).cmp(&rank(b)).then(weight(b).total_cmp(&weight(a))));
    order
}

/// Opens a page.
pub fn show(core: &Core, ctx: &Ctx<'_>, player: Uuid, crate_id: &str, page: usize) -> Result<()> {
    let catalog = core.catalog();
    let Some(def) = catalog.find(crate_id) else {
        return Ok(());
    };
    let lang = &catalog.lang;
    let entries = open::entries(core, ctx, player, def)?;
    let chances = draw::chances(&entries);
    let order = order(&catalog, def);
    let pages = order.len().div_ceil(PER_PAGE).max(1);
    let page = page.min(pages - 1);
    let title = lang.text(player, "preview-title", &[("crate", &def.name)]);
    let mut menu = frame(Menu::chest(6, title), 6, &[BACK, PREVIOUS, OPEN, NEXT, CLOSE])?;
    for (place, index) in order.iter().skip(page * PER_PAGE).take(PER_PAGE).enumerate() {
        let (Some(prize), Some(entry), Some(chance)) =
            (def.prizes.get(*index), entries.get(*index), chances.get(*index))
        else {
            continue;
        };
        let name = open::display_name(&catalog, prize);
        let mut icon = prize.icon.clone();
        // Enchantments of the given item show on the icon.
        if icon.enchantments.is_empty()
            && let Some(first) = prize.items.first()
        {
            icon.enchantments.clone_from(&first.enchantments);
        }
        icon.amount = prize.items.first().map_or(1, |i| i.amount);
        menu = menu
            .set(slot_of(place), items::icon(player, &icon, &name, &lore(&catalog, prize, entry, *chance))?);
    }
    menu = menu.set(BACK, button(player, "minecraft:arrow", &lang.raw("menu-back", &[]), &[])?);
    menu = menu.set(CLOSE, button(player, "minecraft:barrier", &lang.raw("menu-close", &[]), &[])?);
    let page_line =
        lang.raw("menu-page", &[("page", &(page + 1).to_string()), ("pages", &pages.to_string())]);
    let shown = [(PREVIOUS, page > 0, "menu-previous"), (NEXT, page + 1 < pages, "menu-next")];
    for (slot, visible, key) in shown {
        let stack = if visible {
            button(player, "minecraft:spectral_arrow", &lang.raw(key, &[]), std::slice::from_ref(&page_line))?
        } else {
            items::pane("minecraft:black_stained_glass_pane")?
        };
        menu = menu.set(slot, stack);
    }
    let have = open::keys_for(ctx, player, def, Via::Remote)?.map_or(0, |(_, have)| have);
    let values = [("need", def.keys_per_open.to_string()), ("have", have.to_string())];
    let cost = lang.raw("preview-open-lore", &[("need", &values[0].1), ("have", &values[1].1)]);
    let open_name = lang.raw("preview-open", &[]);
    menu = menu.set(OPEN, items::icon(player, &def.key, &open_name, &[cost])?);
    let kind = Kind::Preview { crate_id: def.id.clone(), page };
    super::open(core, ctx, player, &menu, kind)?;
    Ok(())
}

/// A click on the bottom row.
pub fn click(
    core: &Arc<Core>,
    ctx: &Ctx<'_>,
    player: Uuid,
    crate_id: &str,
    page: usize,
    press: Press,
) -> Result<()> {
    let catalog = core.catalog();
    let click = || deliver::sound(ctx, &catalog, player, "minecraft:ui.button.click", 1.0);
    match press.slot {
        BACK => {
            click();
            overview::show(core, ctx, player)
        }
        CLOSE => {
            click();
            ctx.player(player).close_menu()
        }
        PREVIOUS if page > 0 => {
            click();
            show(core, ctx, player, crate_id, page - 1)
        }
        NEXT => {
            let more = catalog.find(crate_id).is_some_and(|d| d.prizes.len() > (page + 1) * PER_PAGE);
            if !more {
                return Ok(());
            }
            click();
            show(core, ctx, player, crate_id, page + 1)
        }
        OPEN => {
            click();
            open::open(core, ctx, player, crate_id, Via::Remote)
        }
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prizes_stay_inside_the_frame() {
        for index in 0..PER_PAGE {
            let slot = slot_of(index);
            assert!((1..=4).contains(&(slot / 9)) && (1..=7).contains(&(slot % 9)));
        }
        assert_eq!((slot_of(0), slot_of(27)), (10, 43));
    }
}
