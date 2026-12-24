//! A key item is only good for crates: it cannot be placed, eaten, used on a mob or turned into
//! something else, so it is never lost by accident.

use soulshale_plugin::abi::events::interact;
use soulshale_plugin::abi::inventories::{Holder, holder};
use soulshale_plugin::abi::item_stack;
use soulshale_plugin::prelude::*;
use soulshale_plugin::{BlockPos, Concurrent, ItemStack, Uuid, WorldHandle, event, raw};

use crate::SoulCrates;
use crate::game::items;
use crate::logic::grid;
use crate::state::{Core, id, lock};

fn is_key(item: &event::ItemRef<'_>) -> Result<bool> {
    Ok(!item.is_empty() && items::key_of(&item.to_owned()?).is_some())
}

/// Whether one of the input slots of the open menu holds a key.
fn key_in_menu(ctx: &Ctx<'_>, player: Uuid, slots: std::ops::Range<u32>) -> bool {
    let menu = ctx.player(player).menu();
    slots.into_iter().any(|slot| menu.slot(slot).is_ok_and(|s: ItemStack| items::key_of(&s).is_some()))
}

/// Whether a crafter block holds a key.
fn key_in_crafter(ctx: &Ctx<'_>, world: WorldHandle, pos: BlockPos) -> Result<bool> {
    let block = Holder {
        size: soulshale_plugin::record_size::<Holder>(),
        kind: holder::BLOCK_ENTITY,
        entity: Uuid::NIL,
        pos,
        world,
        container: 0,
    };
    let mut handles = [item_stack::EMPTY; 9];
    raw::inventories::slots(ctx, &block, 0, &mut handles)?;
    // Each handle is owned: dropping the stack releases it.
    let stacks = handles.map(ItemStack::from_handle);
    Ok(stacks.iter().any(|s| items::key_of(s).is_some()))
}

/// Whether the grid the player crafts in holds a key.
fn key_in_grid(core: &Core, ctx: &Ctx<'_>, player: Uuid) -> bool {
    let at_table = lock(&core.tables).contains(&id(player));
    key_in_menu(ctx, player, grid::crafting(at_table))
}

/// Keeps track of who has a crafting table open: its grid and the player's own look the same
/// from a crafting event.
fn register_tables(load: &mut Load<SoulCrates, Concurrent>) -> Result<()> {
    // Nested: the plugin's own menus fire these from within its calls.
    load.on::<event::InventoryOpen>().nested().handle(|this, _, e| {
        if e.menu_type() == "minecraft:crafting" {
            lock(&this.core.tables).insert(id(e.player()));
        }
        Ok(())
    })?;
    load.on::<event::InventoryClose>().nested().handle(|this, _, e| {
        lock(&this.core.tables).remove(&id(e.player()));
        Ok(())
    })?;
    Ok(())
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
    register_tables(load)?;
    load.on::<event::CraftPrepare>().handle(|this, ctx, e| {
        if key_in_grid(&this.core, ctx, e.player()) {
            empty(&e.result())?;
        }
        Ok(())
    })?;
    load.on::<event::CraftItem>().handle(|this, ctx, e| {
        if key_in_grid(&this.core, ctx, e.player()) {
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
        if key_in_crafter(ctx, e.world(), e.pos())? {
            e.cancel();
        }
        Ok(())
    })?;
    Ok(())
}
