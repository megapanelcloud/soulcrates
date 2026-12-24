//! What the plugin listens to.

use soulshale_plugin::prelude::*;
use soulshale_plugin::{Concurrent, event};

use crate::SoulCrates;
use crate::menus;

mod blocks;
mod keys;
mod players;

/// Registers every handler.
pub fn register(load: &mut Load<SoulCrates, Concurrent>) -> Result<()> {
    load.on::<event::InventoryClick>()
        .handle(|this, ctx, e| menus::on_click(&this.core, ctx, e))?;
    load.on::<event::InventoryDrag>()
        .handle(|this, ctx, e| menus::on_drag(&this.core, ctx, e))?;
    // Nested: closing a menu from this plugin ends its session like any other close.
    load.on::<event::InventoryClose>()
        .nested()
        .handle(|this, _, e| menus::on_close(&this.core, e))?;
    blocks::register(load)?;
    keys::register(load)?;
    players::register(load)
}
