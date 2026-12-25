//! Plays a timeline in a menu. The prize is already owed, so closing the menu, leaving or a
//! crash only skip the show.

use std::sync::Arc;

use soulshale_plugin::prelude::*;
use soulshale_plugin::{ItemStack, Uuid, scheduler};

use super::{Kind, frame};
use crate::catalog::Catalog;
use crate::game::{deliver, items, open};
use crate::logic::anim::{self, Cell, Filler, Pane, Timeline};
use crate::logic::draw::Entry;
use crate::logic::pending::Pending;
use crate::logic::rarity;
use crate::logic::spec::{Animation, CrateDef, ItemSpec};
use crate::logic::text::{escape, strip};
use crate::state::Core;

/// Ticks the won prize stays on screen.
const HOLD: u64 = 60;

/// Builds the stacks of cells.
pub struct Painter {
    viewer: Uuid,
    catalog: Arc<Catalog>,
    language: usize,
    def: Arc<CrateDef>,
    win_pane: String,
}

impl Painter {
    /// A painter for a crate and the prizes won, in the viewer's language.
    #[must_use]
    pub fn new(core: &Core, viewer: Uuid, def: &Arc<CrateDef>, pending: &Pending) -> Painter {
        let catalog = core.catalog();
        let language = core.language(&catalog, viewer);
        let def = Arc::clone(catalog.edition(language).crate_of(def));
        let rarities = &catalog.settings.rarities;
        let best = pending.won.iter().max_by_key(|w| rarity::rank(rarities, &w.rarity));
        let win_pane = best.and_then(|w| rarity::find(rarities, &w.rarity)).map(|r| r.pane.clone());
        let win_pane = win_pane.unwrap_or_else(|| "minecraft:lime_stained_glass_pane".to_owned());
        Painter { viewer, catalog, language, def, win_pane }
    }

    /// The stack of a cell.
    pub fn stack(&self, cell: Cell) -> Result<ItemStack> {
        const COLORS: [&str; 4] = ["purple", "magenta", "blue", "light_blue"];
        match cell {
            Cell::Prize(index) => {
                let prize = self.def.prizes.get(index).ok_or_else(|| Error::msg("no such prize"))?;
                let edition = self.catalog.edition(self.language);
                let rarities = &edition.rarities;
                let lore: Vec<String> = rarity::find(rarities, &prize.rarity)
                    .map(|r| format!("<{0}>{1}</{0}>", r.color, r.name))
                    .into_iter()
                    .collect();
                let mut icon = prize.icon.clone();
                icon.amount = prize.items.first().map_or(1, |i| i.amount);
                items::icon(self.viewer, &icon, &open::display_name(edition, prize), &lore)
            }
            Cell::Pane(pane) => {
                let material = match pane {
                    Pane::Frame => "minecraft:black_stained_glass_pane".to_owned(),
                    Pane::Pointer | Pane::Cursor => "minecraft:lime_stained_glass_pane".to_owned(),
                    Pane::Dim => "minecraft:gray_stained_glass_pane".to_owned(),
                    Pane::Win => self.win_pane.clone(),
                    Pane::Color(n) => {
                        let color = COLORS[usize::from(n) % COLORS.len()];
                        format!("minecraft:{color}_stained_glass_pane")
                    }
                };
                items::pane(&material)
            }
            Cell::Box => {
                let name = self.catalog.edition(self.language).lang.raw("cosmic-box", &[]);
                items::icon(self.viewer, &ItemSpec::new("minecraft:ender_chest"), &name, &[])
            }
        }
    }
}

/// Opens the menu of a timeline and starts it.
pub fn play(
    core: &Arc<Core>,
    ctx: &Ctx<'_>,
    player: Uuid,
    painter: Painter,
    timeline: Timeline,
) -> Result<()> {
    let lang = &painter.catalog.edition(painter.language).lang;
    let title = lang.text(player, "opening-title", &[("crate", &escape(&strip(&painter.def.name)))]);
    let mut menu = Menu::chest(timeline.rows, title);
    // Slots the animation never touches stay framed.
    let used: Vec<u32> = timeline.first.iter().map(|(s, _)| *s).collect();
    menu = frame(menu, timeline.rows, &used)?;
    for (slot, cell) in &timeline.first {
        menu = menu.set(*slot, painter.stack(*cell)?);
    }
    match super::open(core, ctx, player, &menu, Kind::Spin) {
        Ok(Some(serial)) => step(core, player, serial, Arc::new(Show { painter, timeline }), 0),
        // No show without its menu: the prize comes at once.
        other => {
            deliver::deliver(core, ctx, player, true)?;
            other.map(drop)
        }
    }
}

struct Show {
    painter: Painter,
    timeline: Timeline,
}

/// Schedules one frame; it stops when its menu is gone.
fn step(core: &Arc<Core>, player: Uuid, serial: u64, show: Arc<Show>, index: usize) -> Result<()> {
    let Some(frame) = show.timeline.frames.get(index) else {
        return finish(core, player, serial);
    };
    let delay = u64::from(frame.delay);
    let core = Arc::clone(core);
    scheduler::run_on(Owner::of_entity(player), delay, move |ctx| {
        if super::session(&core, player).is_none_or(|s| s.serial != serial) {
            return Ok(());
        }
        let Some(frame) = show.timeline.frames.get(index) else {
            return Ok(());
        };
        for (slot, cell) in &frame.cells {
            let stack = show.painter.stack(*cell)?;
            if !super::set(&core, ctx, player, serial, *slot, &stack)? {
                return super::abandon(&core, ctx, player, serial);
            }
        }
        if let Some(pitch) = frame.tick {
            deliver::sound(ctx, &show.painter.catalog, player, "minecraft:block.note_block.hat", pitch);
        }
        step(&core, player, serial, Arc::clone(&show), index + 1)
    })?;
    Ok(())
}

/// Hands out the prize and closes the menu a moment later.
fn finish(core: &Arc<Core>, player: Uuid, serial: u64) -> Result<()> {
    let core = Arc::clone(core);
    scheduler::run_on(Owner::of_entity(player), 4, move |ctx| {
        if !super::update(&core, player, serial, Kind::Finished) {
            return Ok(());
        }
        deliver::deliver(&core, ctx, player, true)?;
        let core = Arc::clone(&core);
        scheduler::run_on(Owner::of_entity(player), HOLD, move |ctx| {
            let same = super::session(&core, player).is_some_and(|s| s.serial == serial);
            if same && super::owns(&core, ctx, player, serial) {
                ctx.player(player).close_menu()?;
            }
            Ok(())
        })?;
        Ok(())
    })?;
    Ok(())
}

/// Starts the animation of a single prize.
pub fn spin(core: &Arc<Core>, ctx: &Ctx<'_>, player: Uuid, def: &CrateDef, pending: &Pending) -> Result<()> {
    let catalog = core.catalog();
    let Some(def) = catalog.find(&def.id).cloned() else {
        return Ok(());
    };
    let winner = pending.won.first().and_then(|w| def.prizes.iter().position(|p| p.id == w.prize));
    let Some(winner) = winner else {
        return deliver::deliver(core, ctx, player, true).map(drop);
    };
    // What rolls past follows the weights of the prizes this player can still win.
    let mut entries: Vec<Entry> = open::entries(core, ctx, player, &def)?.0;
    if let Some(entry) = entries.get_mut(winner) {
        entry.left = None;
    }
    let timeline = core.random(|rng| {
        let mut filler = Filler { entries: &entries, rng };
        match def.animation {
            Animation::Roulette => anim::roulette(winner, &mut filler),
            Animation::Wheel => anim::wheel(winner, &mut filler),
            Animation::Wonder => anim::wonder(winner, &mut filler),
            _ => anim::csgo(winner, &mut filler),
        }
    });
    play(core, ctx, player, Painter::new(core, player, &def, pending), timeline)
}
