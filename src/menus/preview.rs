//! Every prize of a crate with its real chance for this player.

use std::sync::Arc;

use soulshale_plugin::prelude::*;
use soulshale_plugin::{ItemStack, Uuid};

use super::{Kind, Press, frame, overview};
use crate::catalog::{Catalog, Edition};
use crate::game::open::{self, Via};
use crate::game::{deliver, items};
use crate::logic::booking::{self, Scope};
use crate::logic::draw::{self, Entry};
use crate::logic::rarity;
use crate::logic::spec::{CrateDef, ItemSpec, Prize};
use crate::logic::text::{escape, strip};
use crate::state::Core;

const PER_PAGE: usize = 28;

/// The rows of the menu: as many as the prizes need, so that a small crate looks full.
fn rows(prizes: usize) -> u32 {
    u32::try_from(prizes.div_ceil(7).clamp(1, 4)).unwrap_or(4) + 2
}

/// The slots of the bottom row: back left, close right, paging around the open button.
struct Bar {
    back: u32,
    previous: u32,
    open: u32,
    next: u32,
    close: u32,
}

fn bar(prizes: usize) -> Bar {
    let left = (rows(prizes) - 1) * 9;
    Bar { back: left, previous: left + 3, open: left + 4, next: left + 5, close: left + 8 }
}

/// The slot of the nth prize of a page: four rows of seven inside the frame.
fn slot_of(index: usize) -> u32 {
    let index = u32::try_from(index).unwrap_or(0);
    (index / 7 + 1) * 9 + index % 7 + 1
}

/// The lore of a prize: rarity, chance and what is left of it.
fn lore(
    edition: &Edition,
    prize: &Prize,
    entry: &Entry,
    chance: f64,
    limit: Option<(Scope, u32)>,
) -> Vec<String> {
    let lang = &edition.lang;
    let mut lore: Vec<String> = Vec::new();
    if let Some(r) = rarity::find(&edition.rarities, &prize.rarity) {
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
        if let Some((scope, left)) = limit {
            let key = match scope {
                Scope::Player => "preview-limit-player",
                Scope::Server => "preview-limit-server",
            };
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
pub fn show(core: &Arc<Core>, ctx: &Ctx<'_>, player: Uuid, crate_id: &str, page: usize) -> Result<()> {
    let catalog = core.catalog();
    let Some(def) = catalog.find(crate_id) else {
        return Ok(());
    };
    let edition = core.edition(&catalog, player);
    let (lang, def) = (&edition.lang, edition.crate_of(def));
    let (entries, player_won) = open::entries(core, ctx, player, def)?;
    let wins = core.data().wins.clone();
    let chances = draw::chances(&entries);
    let order = order(&catalog, def);
    let pages = order.len().div_ceil(PER_PAGE).max(1);
    let page = page.min(pages - 1);
    let title = lang.text(player, "preview-title", &[("crate", &escape(&strip(&def.name)))]);
    let (rows, bar) = (rows(def.prizes.len()), bar(def.prizes.len()));
    let used = [bar.back, bar.previous, bar.open, bar.next, bar.close];
    let mut menu = frame(Menu::chest(rows, title), rows, &used)?;
    for (place, index) in order.iter().skip(page * PER_PAGE).take(PER_PAGE).enumerate() {
        let (Some(prize), Some(entry), Some(chance)) =
            (def.prizes.get(*index), entries.get(*index), chances.get(*index))
        else {
            continue;
        };
        let name = open::display_name(edition, prize);
        let mut icon = prize.icon.clone();
        // Enchantments of the given item show on the icon.
        if icon.enchantments.is_empty()
            && let Some(first) = prize.items.first()
        {
            icon.enchantments.clone_from(&first.enchantments);
        }
        icon.amount = prize.items.first().map_or(1, |i| i.amount);
        let everyone = wins.get(&(def.id.clone(), prize.id.clone())).copied().unwrap_or(0);
        let own = player_won.get(*index).copied().unwrap_or(0);
        let limit = booking::binding(prize.limit_player, own, prize.limit_server, everyone);
        let lore = lore(edition, prize, entry, *chance, limit);
        menu = menu.set(slot_of(place), items::icon(player, &icon, &name, &lore)?);
    }
    menu = menu.set(bar.back, button(player, "minecraft:arrow", &lang.raw("menu-back", &[]), &[])?);
    menu = menu.set(bar.close, button(player, "minecraft:barrier", &lang.raw("menu-close", &[]), &[])?);
    let page_line =
        lang.raw("menu-page", &[("page", &(page + 1).to_string()), ("pages", &pages.to_string())]);
    let shown = [(bar.previous, page > 0, "menu-previous"), (bar.next, page + 1 < pages, "menu-next")];
    for (slot, visible, key) in shown {
        let stack = if visible {
            button(player, "minecraft:spectral_arrow", &lang.raw(key, &[]), std::slice::from_ref(&page_line))?
        } else {
            items::pane("minecraft:black_stained_glass_pane")?
        };
        menu = menu.set(slot, stack);
    }
    let (_, have) = open::keys_for(core, ctx, player, def, Via::Remote)?;
    let values = [("need", def.keys_per_open.to_string()), ("have", have.to_string())];
    let cost = lang.raw("preview-open-lore", &[("need", &values[0].1), ("have", &values[1].1)]);
    let open_name = lang.raw("preview-open", &[]);
    menu = menu.set(bar.open, items::icon(player, &def.key, &open_name, &[cost])?);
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
    let Some(def) = catalog.find(crate_id) else {
        return Ok(());
    };
    let bar = bar(def.prizes.len());
    if press.slot == bar.back {
        click();
        overview::show(core, ctx, player)
    } else if press.slot == bar.close {
        click();
        ctx.player(player).close_menu()
    } else if press.slot == bar.previous && page > 0 {
        click();
        show(core, ctx, player, crate_id, page - 1)
    } else if press.slot == bar.next && def.prizes.len() > (page + 1) * PER_PAGE {
        click();
        show(core, ctx, player, crate_id, page + 1)
    } else if press.slot == bar.open {
        click();
        open::open(core, ctx, player, crate_id, Via::Remote)
    } else {
        Ok(())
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

    #[test]
    fn the_menu_grows_with_the_prizes() {
        assert_eq!((rows(1), rows(7), rows(8), rows(28), rows(100)), (3, 3, 4, 6, 6));
        assert_eq!((bar(9).back, bar(9).close, bar(40).open), (27, 35, 49));
    }
}
