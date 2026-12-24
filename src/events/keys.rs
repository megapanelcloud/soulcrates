//! A key item is only good for crates: it cannot be placed, eaten, used on a mob or turned into
//! something else, so it is never lost by accident.

use soulshale_plugin::abi::events::interact;
use soulshale_plugin::prelude::*;
use soulshale_plugin::{Concurrent, ItemStack, Uuid, event, raw};

use crate::SoulCrates;
use crate::game::items;

fn is_key(item: &event::ItemRef<'_>) -> Result<bool> {
    Ok(!item.is_empty() && items::key_of(&item.to_owned()?).is_some())
}

/// Whether one of the input slots of the open menu holds a key.
fn key_in_menu(ctx: &Ctx<'_>, player: Uuid, slots: std::ops::Range<u32>) -> bool {
    let menu = ctx.player(player).menu();
    slots.into_iter().any(|slot| menu.slot(slot).is_ok_and(|s: ItemStack| items::key_of(&s).is_some()))
}

/// The input slots of a crafting menu: 3×3 at a table, 2×2 in the inventory.
fn crafting_inputs(ctx: &Ctx<'_>, player: Uuid) -> bool {
    key_in_menu(ctx, player, 1..10)
}

/// Makes an offered result disappear.
fn empty(result: &event::ItemRef<'_>) -> Result<()> {
    if result.is_empty() {
        return Ok(());
    }
    raw::items::set_count(result.handle(), 0)
}

/// Registers the handlers.
pub fn register(load: &mut Load<SoulCrates, Concurrent>) -> Result<()> {
    load.on::<event::BlockPlace>().handle(|_, _, e| {
        if is_key(&e.item())? {
            e.cancel();
        }
        Ok(())
    })?;
    load.on::<event::PlayerItemConsume>().handle(|_, _, e| {
        if is_key(&e.item())? {
            e.cancel();
        }
        Ok(())
    })?;
    load.on::<event::PlayerInteract>().handle(|_, _, e| {
        // Throwing and drawing start with a use in the air.
        if e.action() == interact::USE_ITEM && is_key(&e.item())? {
            e.cancel();
        }
        Ok(())
    })?;
    load.on::<event::PlayerInteractEntity>().handle(|_, _, e| {
        if is_key(&e.item())? {
            e.cancel();
        }
        Ok(())
    })?;
    load.on::<event::CraftPrepare>().handle(|_, ctx, e| {
        if crafting_inputs(ctx, e.player()) {
            empty(&e.result())?;
        }
        Ok(())
    })?;
    load.on::<event::CraftItem>().handle(|_, ctx, e| {
        if crafting_inputs(ctx, e.player()) {
            e.cancel();
        }
        Ok(())
    })?;
    load.on::<event::AnvilPrepare>().handle(|_, ctx, e| {
        if key_in_menu(ctx, e.player(), 0..2) {
            empty(&e.result())?;
        }
        Ok(())
    })?;
    // Smithing table, grindstone, stonecutter, loom and cartography table.
    load.on::<event::PrepareResult>().handle(|_, ctx, e| {
        let inputs = match e.menu_type() {
            "minecraft:smithing" | "minecraft:loom" => 0..3,
            "minecraft:stonecutter" => 0..1,
            _ => 0..2,
        };
        if key_in_menu(ctx, e.player(), inputs) {
            empty(&e.result())?;
        }
        Ok(())
    })?;
    load.on::<event::CrafterCraft>().handle(|_, ctx, e| {
        let crafter = soulshale_plugin::World(e.world());
        let _ = crafter;
        if crate::events::keys::key_in_crafter(ctx, e.world(), e.pos())? {
            e.cancel();
        }
        Ok(())
    })?;
    Ok(())
}
