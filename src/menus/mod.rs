//! The plugin's menus. Every click in one of them is cancelled, so nothing shown can ever be
//! taken out; what a click does depends on the player's session.
//!
//! A write goes into whatever the player has open, so each menu carries the token of its
//! session in its first slot and nothing is written without finding it there.

use std::sync::Arc;

use soulshale_plugin::abi::events::{click, menu_flag};
use soulshale_plugin::event::{ClickEvent, DragEvent, MenuEvent};
use soulshale_plugin::prelude::*;
use soulshale_plugin::{ItemStack, Uuid, scheduler};

use crate::game::{deliver, items};
use crate::logic::closing::{self, Closed};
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
    /// Set while the menu is being opened.
    opening: bool,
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

/// Opens a menu and remembers what it is. Returns its serial, or `None` if something kept the
/// menu from opening.
pub fn open(core: &Arc<Core>, ctx: &Ctx<'_>, player: Uuid, menu: &Menu, kind: Kind) -> Result<Option<u64>> {
    let serial = core.serial();
    let session = Session { serial, kind, opening: true };
    let before = lock(&core.sessions).insert(id(player), session);
    let opened = ctx.player(player).open(menu).and_then(|_| stamp(ctx, player, &core.token(serial)));
    // One of the plugin's own menus took the place of a running animation.
    if before.is_some_and(|s| matches!(s.kind, Kind::Spin)) {
        hand_out(core, player)?;
    }
    let mut sessions = lock(&core.sessions);
    match opened {
        Ok(true) => {
            if let Some(session) = sessions.get_mut(&id(player)).filter(|s| s.serial == serial) {
                session.opening = false;
            }
            Ok(Some(serial))
        }
        other => {
            sessions.remove(&id(player));
            other.map(|_| None)
        }
    }
}

/// Puts the session's token on the first slot of the menu that just opened. `false` if that
/// is not a menu of this plugin.
fn stamp(ctx: &Ctx<'_>, player: Uuid, token: &str) -> Result<bool> {
    let view = ctx.player(player).menu();
    let first = view.slot(0)?;
    if !items::is_marked(&first) {
        return Ok(false);
    }
    items::stamp(&first, token)?;
    view.set_slot(0, &first)?;
    Ok(true)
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

/// Whether the player's open menu is the one of this session.
#[must_use]
pub fn owns(core: &Core, ctx: &Ctx<'_>, player: Uuid, serial: u64) -> bool {
    let first = ctx.player(player).menu().slot(0);
    first.is_ok_and(|first| items::token(&first).as_deref() == Some(core.token(serial).as_str()))
}

/// Puts a stack into a slot of the session's menu. `false`, with nothing written, if the
/// player has something else open. Nothing can change the menu between the two: both run in
/// the same step of the player's owner.
pub fn set(
    core: &Core,
    ctx: &Ctx<'_>,
    player: Uuid,
    serial: u64,
    slot: u32,
    stack: &ItemStack,
) -> Result<bool> {
    if !owns(core, ctx, player, serial) {
        return Ok(false);
    }
    let view = ctx.player(player).menu();
    if slot == 0 {
        let first = stack.try_clone()?;
        items::stamp(&first, &core.token(serial))?;
        view.set_slot(slot, &first)?;
    } else {
        view.set_slot(slot, stack)?;
    }
    Ok(true)
}

/// Ends a session whose menu is gone and hands out what its animation showed.
pub fn abandon(core: &Arc<Core>, ctx: &Ctx<'_>, player: Uuid, serial: u64) -> Result<()> {
    let ended = {
        let mut sessions = lock(&core.sessions);
        let same = sessions.get(&id(player)).is_some_and(|s| s.serial == serial);
        same.then(|| sessions.remove(&id(player))).flatten()
    };
    if ended.is_some_and(|s| matches!(s.kind, Kind::Spin)) {
        deliver::deliver(core, ctx, player, true)?;
    }
    Ok(())
}

/// Hands out the owed prize in the next step of the player's owner.
fn hand_out(core: &Arc<Core>, player: Uuid) -> Result<()> {
    let core = Arc::clone(core);
    scheduler::run_on(Owner::of_entity(player), 0, move |ctx| {
        deliver::deliver(&core, ctx, player, true).map(drop)
    })?;
    Ok(())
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
    let session = session(core, player).filter(|s| owns(core, ctx, player, s.serial));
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
        let same = self::session(&core, player).is_some_and(|now| now.serial == session.serial);
        if !same || !owns(&core, ctx, player, session.serial) {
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

/// A menu closed, or another one took its place. A running animation is skipped: the prize
/// is handed out at once.
pub fn on_close(core: &Arc<Core>, e: &mut MenuEvent<'_>) -> Result<()> {
    let player = e.player();
    let replaced = e.flags() & menu_flag::REPLACED != 0;
    let gone = e.flags() & (menu_flag::PLAYER_LEFT | menu_flag::UNUSABLE) != 0;
    let what = {
        let mut sessions = lock(&core.sessions);
        let Some(session) = sessions.get(&id(player)) else {
            return Ok(());
        };
        let spinning = matches!(session.kind, Kind::Spin);
        let what = closing::closed(replaced, session.opening, spinning, gone);
        if what != Closed::Keep {
            sessions.remove(&id(player));
        }
        what
    };
    if what == Closed::EndAndDeliver {
        hand_out(core, player)?;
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
