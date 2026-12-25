//! `SoulCrates`: crates opened with keys, after the example of `CrazyCrates`. This file only
//! starts the plugin and registers it.

mod catalog;
mod commands;
mod config;
mod events;
mod game;
mod lang;
pub mod logic;
mod menus;
mod placeholders;
mod state;
mod storage;

use std::sync::Arc;

use soulshale_plugin::{
    Concurrent, ConcurrentPlugin, Ctx, Error, Load, Owner, Player, Result, data_dir, scheduler,
};

use crate::game::{check, console, holograms, transfer};
use crate::state::Core;
use crate::storage::Storage;

struct SoulCrates {
    core: Arc<Core>,
}

impl ConcurrentPlugin for SoulCrates {
    fn load(load: &mut Load<Self, Concurrent>) -> Result<Self> {
        let storage = Storage::new(data_dir()?);
        storage
            .write_defaults()
            .map_err(|e| Error::msg(format!("the default files cannot be written: {e}")))?;
        let mut problems = Vec::new();
        let core = Core::new(storage, &mut problems)
            .map_err(|e| Error::msg(format!("the saved data cannot be read: {e}")))?;
        for problem in problems {
            soulshale_plugin::warn!("{problem}");
        }
        let core = Arc::new(core);
        commands::register(load)?;
        events::register(load)?;
        placeholders::register(Arc::clone(&core));
        Ok(SoulCrates { core })
    }

    /// Item stacks and entities exist only once the server has its data.
    fn enable(&self, _ctx: &Ctx<'_>) -> Result<()> {
        let catalog = self.core.catalog();
        for problem in check::items(&catalog) {
            soulshale_plugin::warn!("{problem}");
        }
        soulshale_plugin::info!("{} crates loaded", catalog.crates.len());
        let core = Arc::clone(&self.core);
        scheduler::run_on(Owner::Global, 0, move |_| holograms::rebuild(&core))?;
        // After a plugin reload players are online already.
        for player in Player::online()? {
            let (core, player) = (Arc::clone(&self.core), player.uuid());
            scheduler::run_on(Owner::of_entity(player), 1, move |ctx| {
                // What was open before the reload is unknown, a crafting table included.
                if let Err(e) = ctx.player(player).close_menu() {
                    soulshale_plugin::debug!("could not close a menu: {e}");
                }
                events::players::restore_language(&core, ctx, player);
                events::players::welcome(&core, ctx, player)
            })?;
        }
        Ok(())
    }

    fn disable(&self, ctx: &Ctx<'_>) -> Result<()> {
        menus::close_all(&self.core, ctx, true);
        // Bound first: the entities are removed without the lock.
        let holograms = std::mem::take(&mut *state::lock(&self.core.holograms));
        drop(holograms);
        transfer::close(&self.core, ctx);
        console::close(&self.core, ctx);
        self.core.storage.flush();
        Ok(())
    }
}

soulshale_plugin::export_plugin!(concurrent SoulCrates);
