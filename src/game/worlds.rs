//! Where a player looks, and the name a world is saved under.

use soulshale_plugin::abi::worlds::{ray_hit, raytrace_flag};
use soulshale_plugin::prelude::*;
use soulshale_plugin::{BlockPos, Uuid, Vec3, WorldHandle};

/// How far a block can be picked, in blocks.
const REACH: f64 = 6.0;

/// The world's dimension key, e.g. `minecraft:overworld`.
#[allow(unsafe_code, reason = "the SDK hands the key out as a borrowed ABI string only")]
pub fn key(world: WorldHandle) -> Result<String> {
    let mut key = String::new();
    // SAFETY: the host's string is valid while the closure runs, and it is copied there.
    World(world).info(|info| key = unsafe { info.dimension.to_str() }.unwrap_or_default().to_owned())?;
    if key.is_empty() { Err(Error::msg("the world has no name")) } else { Ok(key) }
}

/// The block the player looks at.
pub fn looked_at(ctx: &Ctx<'_>, player: Uuid) -> Result<Option<(WorldHandle, BlockPos)>> {
    let at = ctx.entity(player).location()?;
    let (yaw, pitch) = (f64::from(at.yaw).to_radians(), f64::from(at.pitch).to_radians());
    let from = Vec3 { x: at.pos.x, y: at.pos.y + 1.62, z: at.pos.z };
    let to = Vec3 {
        x: from.x - yaw.sin() * pitch.cos() * REACH,
        y: from.y - pitch.sin() * REACH,
        z: from.z + yaw.cos() * pitch.cos() * REACH,
    };
    let flags = raytrace_flag::BLOCKS | raytrace_flag::OUTLINE;
    let hit = ctx.world(at.world).raytrace(from, to, flags, player)?;
    Ok((hit.kind == ray_hit::BLOCK).then_some((at.world, hit.block)))
}
