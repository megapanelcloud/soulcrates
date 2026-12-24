//! The plugin's menus. Every click in one of them is cancelled, so nothing shown can ever be
//! taken out; what a click does depends on the player's session.

use std::sync::Arc;

use soulshale_plugin::abi::events::{click, menu_flag};
use soulshale_plugin::event::{ClickEvent, DragEvent, MenuEvent};
use soulshale_plugin::prelude::*;
use soulshale_plugin::{ItemStack, Uuid, scheduler};

use crate::game::{deliver, items};
use crate::state::{Core, id, lock};

pub mod animation;
pub mod cosmic;
pub mod overview;
pub mod preview;

/// What a player's open menu is.
#[derive(Clone, Debug)]
pub enum Kind {
    /// The crate list, with the crate of each slot.
    Overview(Vec<(u32, String)>),
    /// The prizes of a crate.
    Preview {
        /// The crate.
        crate_id: String,
        /// From 0.
        page: usize,
    },
    /// A running animation.
    Spin,
    /// An animation that has handed out its prize.
    Finished,
    /// Picking the boxes of a cosmic crate.
    Picking(cosmic::Picking),
}

/// An open menu of the plugin.
#[derive(Clone, Debug)]
pub struct Session {
    /// Tells the menus of one player apart.
    pub serial: u64,
    /// What it shows.
    pub kind: Kind,
}

/// Whether the player is in the middle of an animation.
#[must_use]
pub fn is_opening(core: &Core, player: Uuid) -> bool {
    lock(&core.sessions).get(&id(player)).is_some_and(|s| matches!(s.kind, Kind::Spin))
}

/// The player's session.
#[must_use]
pub fn session(core: &Core, player: Uuid) -> Option<Session> {
    lock(&core.sessions).get(&id(player)).cloned()
}

/// Opens a menu and remembers what it is. Returns its serial.
pub fn open(core: &Core, ctx: &Ctx<'_>, player: Uuid, menu: &Menu, kind: Kind) -> Result<u64> {
    let serial = core.serial();
    lock(&core.sessions).insert(id(player), Session { serial, kind });
    if let Err(e) = ctx.player(player).open(menu) {
        lock(&core.sessions).remove(&id(player));
        return Err(e);
    }
    Ok(serial)
}

/// Replaces what the session is, if it is still the one with `serial`.
pub fn update(core: &Core, player: Uuid, serial: u64, kind: Kind) -> bool {
    match lock(&core.sessions).get_mut(&id(player)) {
        Some(session) if session.serial == serial => {
            session.kind = kind;
            true
        }
        _ => false,
    }
}

/// Puts a stack into a slot of the open menu.
pub fn set(ctx: &Ctx<'_>, player: Uuid, slot: u32, stack: &ItemStack) -> Result<()> {
    ctx.player(player).menu().set_slot(slot, stack)
}

/// Whether the open menu is one of the plugin's: its first slot carries the mark.
fn ours(ctx: &Ctx<'_>, player: Uuid) -> bool {
    ctx.player(player).menu().slot(0).is_ok_and(|first| items::is_marked(&first))
}

/// A click. In the plugin's menus nothing ever moves.
pub fn on_click(core: &Arc<Core>, ctx: &Ctx<'_>, e: &mut ClickEvent<'_>) -> Result<()> {
    if e.flags() & menu_flag::PLUGIN == 0 {
        return Ok(());
    }
    let player = e.player();
    let session = session(core, player);
    if session.is_none() && !ours(ctx, player) {
        return Ok(());
    }
    e.cancel();
    let Some(session) = session else {
        return Ok(());
    };
    // Only plain clicks act; number keys, drops and double clicks do nothing.
    let (button, mode) = (e.button(), e.click());
    let Ok(slot) = u32::try_from(e.slot()) else {
        return Ok(());
    };
    if mode != click::PICKUP && mode != click::QUICK_MOVE {
        return Ok(());
    }
    let pressed = Press { slot, right: button == 1 };
    // Acting in the next step keeps the click itself quick and lets menus change.
    let core = Arc::clone(core);
    scheduler::run_on(Owner::of_entity(player), 0, move |ctx| {
        if self::session(&core, player).is_none_or(|now| now.serial != session.serial) {
            return Ok(());
        }
        match &session.kind {
            Kind::Overview(crates) => overview::click(&core, ctx, player, crates, pressed),
            Kind::Preview { crate_id, page } => preview::click(&core, ctx, player, crate_id, *page, pressed),
            Kind::Picking(picking) => cosmic::click(&core, ctx, player, session.serial, picking, pressed),
            Kind::Spin | Kind::Finished => Ok(()),
        }
    })?;
    Ok(())
}

/// A click that may act.
#[derive(Clone, Copy, Debug)]
pub struct Press {
    /// The clicked slot.
    pub slot: u32,
    /// With the right button.
    pub right: bool,
}

/// A drag over one of the plugin's menus is cancelled as well.
pub fn on_drag(core: &Core, ctx: &Ctx<'_>, e: &mut DragEvent<'_>) -> Result<()> {
    let player = e.player();
    if lock(&core.sessions).contains_key(&id(player)) && ours(ctx, player) {
        e.cancel();
    }
    Ok(())
}

/// A menu closed. A running animation is skipped: the prize is handed out at once.
pub fn on_close(core: &Arc<Core>, e: &mut MenuEvent<'_>) -> Result<()> {
    // Another menu takes its place: `open` has already noted the new one.
    if e.flags() & menu_flag::REPLACED != 0 {
        return Ok(());
    }
    let player = e.player();
    let closed = lock(&core.sessions).remove(&id(player));
    let gone = menu_flag::PLAYER_LEFT | menu_flag::UNUSABLE;
    if closed.is_some_and(|s| matches!(s.kind, Kind::Spin)) && e.flags() & gone == 0 {
        let core = Arc::clone(core);
        scheduler::run_on(Owner::of_entity(player), 0, move |ctx| {
            deliver::deliver(&core, ctx, player, true).map(drop)
        })?;
    }
    Ok(())
}

/// Closes the plugin's menus. A running animation is only closed when `animations` is set;
/// its prize stays owed then and is handed out later.
pub fn close_all(core: &Core, ctx: &Ctx<'_>, animations: bool) {
    let players: Vec<u128> = {
        let mut sessions = lock(&core.sessions);
        let close: Vec<u128> = sessions
            .iter()
            .filter(|(_, s)| animations || !matches!(s.kind, Kind::Spin))
            .map(|(player, _)| *player)
            .collect();
        close.iter().for_each(|player| drop(sessions.remove(player)));
        close
    };
    for player in players {
        #[allow(clippy::cast_possible_truncation, reason = "the two halves")]
        let uuid = Uuid { hi: (player >> 64) as u64, lo: player as u64 };
        if let Err(e) = ctx.player(uuid).close_menu() {
            soulshale_plugin::debug!("could not close a menu: {e}");
        }
    }
}

/// A frame of black glass around the menu.
pub fn frame(menu: Menu, rows: u32, used: &[u32]) -> Result<Menu> {
    let mut menu = menu;
    let pane = items::pane("minecraft:black_stained_glass_pane")?;
    for slot in 0..rows * 9 {
        let (row, column) = (slot / 9, slot % 9);
        let edge = row == 0 || row == rows - 1 || column == 0 || column == 8;
        if edge && !used.contains(&slot) {
            menu = menu.set(slot, pane.try_clone()?);
        }
    }
    Ok(menu)
}
