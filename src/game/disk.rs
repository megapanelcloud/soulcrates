//! Waiting until a player's saved data is on disk. Saving is not enough: the server may only
//! have noted the save and write it later, and whatever must never happen twice after a crash
//! waits for it.

use soulshale_plugin::prelude::*;
use soulshale_plugin::{OfflinePlayer, Uuid, scheduler};

use crate::logic::saved::numbers;
use crate::logic::text;

/// From this look on there are ten seconds between two.
const SLOW_FROM: u32 = 40;
/// The look about a minute after the first.
const A_MINUTE: u32 = 45;

/// Whether the player's saved data holds at least this number under a key and survives a
/// killed server. Reads the file.
pub fn holds(player: u128, key: &str, at_least: i64) -> Result<bool> {
    let player = OfflinePlayer::of(Uuid::from_u128(player));
    let Some(bytes) = player.saved_data()? else {
        return Ok(false);
    };
    let held = numbers(&bytes).map_err(Error::msg)?.get(key).is_some_and(|n| *n >= at_least);
    // What was read may only be noted by the server yet. Asked after the read: then that, or
    // something newer, is on disk.
    Ok(held && player.data_on_disk()?)
}

/// What waits for a number to reach the disk.
struct Watch {
    player: u128,
    key: &'static str,
    number: i64,
    /// Whether a save was asked for, so that a long wait means something is wrong.
    urgent: bool,
}

/// Runs `then` once the player's data on disk holds a number that was just saved.
pub fn once_it_holds(
    player: u128,
    key: &'static str,
    number: i64,
    then: impl FnOnce() -> Result<()> + Send + 'static,
) -> Result<()> {
    look(Watch { player, key, number, urgent: true }, 0, then)
}

/// The same for a number that gets there with the server's own next save.
pub fn when_saved(
    player: u128,
    key: &'static str,
    number: i64,
    then: impl FnOnce() -> Result<()> + Send + 'static,
) -> Result<()> {
    look(Watch { player, key, number, urgent: false }, SLOW_FROM, then)
}

/// Looks in the background, since a save may take a while: often at first, then every ten
/// seconds. A check that fails is not repeated forever.
fn look(watch: Watch, tries: u32, then: impl FnOnce() -> Result<()> + Send + 'static) -> Result<()> {
    let delay = match tries {
        0 => 0,
        1..10 => 2,
        10..SLOW_FROM => 10,
        _ => 200,
    };
    scheduler::run_on(Owner::Background, delay, move |_| {
        let held = match holds(watch.player, watch.key, watch.number) {
            Ok(held) => held,
            Err(e) if tries >= A_MINUTE => {
                soulshale_plugin::warn!("cannot check a saved player, not waiting longer: {e}");
                return Ok(());
            }
            Err(e) => {
                soulshale_plugin::debug!("cannot check a saved player: {e}");
                false
            }
        };
        if held {
            return then();
        }
        if watch.urgent && tries == A_MINUTE {
            soulshale_plugin::warn!(
                "the data of player {} has not reached the disk for a minute; what waits for it \
                 is held back. Check the free space and the rights of the world folder.",
                text::uuid(watch.player)
            );
        }
        look(watch, tries.saturating_add(1), then)
    })?;
    Ok(())
}
