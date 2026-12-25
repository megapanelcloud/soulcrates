//! Floating texts above crate blocks and the prize that pops out of a quick crate. Both are
//! entities only clients see: they are never saved and cannot be touched.

use std::sync::Arc;

use soulshale_plugin::nbt::{Compound, Nbt};
use soulshale_plugin::prelude::*;
use soulshale_plugin::{
    BlockPos, FakeEntity, ItemStack, Location, Player, PlayerView, Uuid, Vec3, scheduler,
};

use crate::logic::pending::Won;
use crate::logic::text::fill;
use crate::placeholders;
use crate::state::{Core, lock};

/// How far away a hologram is sent.
const RANGE: f64 = 24.0;

fn text_display(key: &str, markup: &str) -> Result<Compound> {
    let json = Text::mini(markup);
    Ok(Compound::new()
        .with(key, Nbt::from_json(json.as_str())?)
        .with("billboard", "center")
        .with("alignment", "center")
        .with("line_width", 240)
        .with("shadow", true))
}

fn spawn(kind: &str, at: Location, data: &Compound) -> Result<FakeEntity> {
    FakeEntity::builder(Key::of(kind)?, at).nbt(&data.to_bytes()).range(RANGE).spawn()
}

fn online() -> Result<Vec<Uuid>> {
    Ok(Player::online()?.iter().map(Player::uuid).collect())
}

/// Removes every hologram and puts up new ones.
pub fn rebuild(core: &Core) -> Result<()> {
    // Bound first, so that the lock is free while the entities are removed.
    let old = std::mem::take(&mut *lock(&core.holograms));
    drop(old);
    let catalog = core.catalog();
    if !catalog.settings.holograms {
        return Ok(());
    }
    let spots = core.data().spots.clone();
    let players = online()?;
    let readers: Vec<usize> = players.iter().map(|p| core.language(&catalog, *p)).collect();
    let mut shown = Vec::new();
    for spot in spots {
        let Some(def) = catalog.find(&spot.crate_id) else {
            continue;
        };
        let Ok(world) = World::find(&spot.world) else {
            continue;
        };
        if def.hologram.is_empty() {
            continue;
        }
        let (x, y, z) = spot.pos;
        let pos =
            Vec3 { x: f64::from(x) + 0.5, y: f64::from(y) + def.hologram_height, z: f64::from(z) + 0.5 };
        let at = Location { world: world.0, pos, yaw: 0.0, pitch: 0.0 };
        let texts: Vec<String> = (0..catalog.editions())
            .map(|i| {
                let def = catalog.edition(i).crate_of(def);
                let lines: Vec<String> =
                    def.hologram.iter().map(|l| fill(l, &[("crate", &def.name)])).collect();
                placeholders::shown(None, lines.join("<reset><newline>"))
            })
            .collect();
        // One entity per text: languages that read the same share it.
        let mut hologram: Vec<Arc<FakeEntity>> = Vec::new();
        for (i, text) in texts.iter().enumerate() {
            let same = texts.iter().position(|t| t == text).and_then(|first| hologram.get(first));
            let entity = if let Some(same) = same.filter(|_| hologram.len() == i) {
                Arc::clone(same)
            } else {
                let entity = spawn("minecraft:text_display", at, &text_display("text", text)?)?;
                let viewers: Vec<Uuid> = players
                    .iter()
                    .zip(&readers)
                    .filter(|(_, reads)| texts.get(**reads) == Some(text))
                    .map(|(player, _)| *player)
                    .collect();
                entity.show(&PlayerView::for_all(&viewers))?;
                Arc::new(entity)
            };
            hologram.push(entity);
        }
        shown.push(hologram);
    }
    lock(&core.holograms).extend(shown);
    Ok(())
}

/// Lets a player see the holograms in their language.
pub fn show(core: &Core, player: Uuid) -> Result<()> {
    let view = PlayerView::of(player);
    let language = core.language(&core.catalog(), player);
    let all = lock(&core.holograms).clone();
    for hologram in all {
        let Some(mine) = hologram.get(language).or_else(|| hologram.first()) else {
            continue;
        };
        for other in hologram.iter().filter(|other| !Arc::ptr_eq(other, mine)) {
            other.hide(&view)?;
        }
        mine.show(&view)?;
    }
    Ok(())
}

/// Shows the won item and its name above the crate for two seconds.
pub fn pop(ctx: &Ctx<'_>, player: Uuid, pos: BlockPos, name: &str, won: &Won) -> Result<()> {
    let world = ctx.player(player).entity().location()?.world;
    let at = |height: f64| Location {
        world,
        pos: Vec3 { x: f64::from(pos.x) + 0.5, y: f64::from(pos.y) + height, z: f64::from(pos.z) + 0.5 },
        yaw: 0.0,
        pitch: 0.0,
    };
    let name = text_display("text", name)?;
    let mut shown = vec![spawn("minecraft:text_display", at(1.0), &name)?];
    if let Some(nbt) = won.items.first() {
        let stack = ItemStack::from_nbt(nbt)?;
        let item = Compound::new()
            .with("item", Nbt::Compound(Compound::from_bytes(&stack.to_nbt()?)?))
            .with("billboard", "vertical");
        shown.push(spawn("minecraft:item_display", at(1.75), &item)?);
    }
    let viewers = [player];
    let view = PlayerView::for_all(&viewers);
    for entity in &shown {
        entity.show(&view)?;
    }
    // Dropping removes them, also when the task never runs.
    scheduler::run_on(Owner::Global, 40, move |_| {
        drop(shown);
        Ok(())
    })?;
    Ok(())
}
