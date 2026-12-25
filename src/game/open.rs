//! Opening a crate: check, decide the prizes, take the keys, write down what is owed, and only
//! then animate.

use std::sync::Arc;
use std::time::Duration;

use soulshale_plugin::abi::game_mode;
use soulshale_plugin::abi::players::player_flag;
use soulshale_plugin::prelude::*;
use soulshale_plugin::{BlockPos, ItemStack, Player, Uuid, scheduler};

use crate::catalog::{Catalog, Edition};
use crate::game::{deliver, items, wallet};
use crate::logic::booking::{self, Purse};
use crate::logic::draw::{self, Entry};
use crate::logic::pending::{Pending, Won};
use crate::logic::rarity;
use crate::logic::spec::{Animation, CrateDef, Prize};
use crate::logic::spot::Wins;
use crate::logic::text::{self, title_case};
use crate::menus;
use crate::state::Core;
use crate::storage::DataFile;

/// Where an opening was asked for.
#[derive(Clone, Copy, Debug)]
pub enum Via {
    /// A click on a crate block: key items go first.
    Block(BlockPos),
    /// A menu or a command: virtual keys go first.
    Remote,
    /// Without keys, by an admin.
    Free,
}

/// Opens in the next step of the player's owner, where menus may open and writes apply.
pub fn request(core: &Arc<Core>, player: Uuid, crate_id: &str, via: Via) -> Result<()> {
    let core = Arc::clone(core);
    let crate_id = crate_id.to_owned();
    scheduler::run_on(Owner::of_entity(player), 0, move |ctx| open(&core, ctx, player, &crate_id, via))?;
    Ok(())
}

fn refuse(edition: &Edition, player: Uuid, key: &str, values: &[(&str, &str)]) -> Result<()> {
    Player::new(player).send(edition.lang.message(player, key, values))
}

/// Whether the player may start something now; tells why not.
pub fn ready(core: &Arc<Core>, ctx: &Ctx<'_>, player: Uuid, catalog: &Catalog) -> Result<bool> {
    let subject = Player::new(player);
    let edition = core.edition(catalog, player);
    if !subject.has_permission("soulcrates.open")? {
        refuse(edition, player, "no-permission", &[])?;
        return Ok(false);
    }
    if menus::is_opening(core, player) {
        refuse(edition, player, "already-open", &[])?;
        return Ok(false);
    }
    // An earlier prize is handed out first, so only one is ever owed.
    if deliver::deliver(core, ctx, player, true)? == deliver::Outcome::Waiting {
        return Ok(false);
    }
    if !wallet::alive(ctx, player) || subject.info()?.game_mode == game_mode::SPECTATOR {
        refuse(edition, player, "not-now", &[])?;
        return Ok(false);
    }
    Ok(true)
}

/// The pause between two uses of a quick crate.
const QUICK_PAUSE: Duration = Duration::from_millis(700);

/// Opens a crate for a player. Runs on the player's owner.
pub fn open(core: &Arc<Core>, ctx: &Ctx<'_>, player: Uuid, crate_id: &str, via: Via) -> Result<()> {
    let catalog = core.catalog();
    let Some(def) = catalog.find(crate_id).cloned() else {
        return refuse(core.edition(&catalog, player), player, "unknown-crate", &[("crate", crate_id)]);
    };
    // A held mouse button clicks again and again; without a menu nothing else would stop it.
    if def.animation == Animation::Quick
        && matches!(via, Via::Block(_))
        && core.repeated(player, "quick", QUICK_PAUSE)
    {
        return Ok(());
    }
    if !ready(core, ctx, player, &catalog)? {
        return Ok(());
    }
    let free = matches!(via, Via::Free);
    if def.animation == Animation::Cosmic && !free {
        return menus::cosmic::pick(core, ctx, player, &def, via);
    }
    let mut openings = 1;
    if def.animation == Animation::Quick
        && matches!(via, Via::Block(_))
        && ctx.player(player).state()?.flags & player_flag::SNEAKING != 0
    {
        let (_, have) = keys_for(core, ctx, player, &def, via)?;
        openings = booking::openings(have, def.keys_per_open, def.mass_open);
    }
    let draws = if def.animation == Animation::Cosmic { def.picks } else { openings };
    let Some(pending) = perform(core, ctx, player, &def, Request { via, draws, openings })? else {
        return Ok(());
    };
    present(core, ctx, player, &def, via, &pending)
}

/// Shows an opening whose prizes are already owed.
fn present(
    core: &Arc<Core>,
    ctx: &Ctx<'_>,
    player: Uuid,
    def: &CrateDef,
    via: Via,
    pending: &Pending,
) -> Result<()> {
    match def.animation {
        Animation::Quick => {
            if let (Via::Block(pos), Some(best)) = (via, pending.won.first()) {
                let catalog = core.catalog();
                let name = deliver::prize_name(core.edition(&catalog, player), &def.id, best);
                crate::game::holograms::pop(ctx, player, pos, &name, best)?;
            }
            deliver::deliver(core, ctx, player, true)?;
            Ok(())
        }
        // A free cosmic opening has no boxes to pick.
        Animation::Cosmic => menus::cosmic::reveal_free(core, ctx, player, def, pending),
        _ => menus::animation::spin(core, ctx, player, def, pending),
    }
}

/// The keys that would pay an opening.
pub fn keys_for(core: &Core, ctx: &Ctx<'_>, player: Uuid, def: &CrateDef, via: Via) -> Result<(Purse, u32)> {
    let items = wallet::physical(core, ctx, player, &def.id)?;
    let balance = u32::try_from(wallet::balance(ctx, player, &def.id)?).unwrap_or(u32::MAX);
    Ok(booking::purse(items, balance, matches!(via, Via::Block(_)), def.keys_per_open))
}

/// How much is asked for.
#[derive(Clone, Copy, Debug)]
pub struct Request {
    /// From where.
    pub via: Via,
    /// Prizes to draw.
    pub draws: u32,
    /// Openings paid and counted.
    pub openings: u32,
}

/// The draw's view of every prize for this player, with how often it already won each.
pub fn entries(core: &Core, ctx: &Ctx<'_>, player: Uuid, def: &CrateDef) -> Result<(Vec<Entry>, Vec<u32>)> {
    let subject = Player::new(player);
    let mut out = Vec::with_capacity(def.prizes.len());
    let mut player_won = Vec::with_capacity(def.prizes.len());
    for prize in &def.prizes {
        let mut blocked = false;
        if let Some(node) = &prize.blocked_permission {
            blocked |= subject.has_permission(node)?;
        }
        out.push(Entry { weight: prize.weight, left: None, blocked });
        let limited = prize.limit_player > 0;
        player_won.push(if limited { wallet::won(ctx, player, &def.id, &prize.id)? } else { 0 });
    }
    apply_limits(&core.data().wins, def, &mut out, &player_won);
    Ok((out, player_won))
}

fn apply_limits(wins: &Wins, def: &CrateDef, entries: &mut [Entry], player_won: &[u32]) {
    for ((prize, entry), won) in def.prizes.iter().zip(entries).zip(player_won) {
        let everyone = wins.get(&(def.id.clone(), prize.id.clone())).copied().unwrap_or(0);
        entry.left = booking::left(prize.limit_player, *won, prize.limit_server, everyone);
    }
}

/// Draws and counts server-limited wins in one step, so two players never win the last one.
fn reserve(core: &Core, def: &CrateDef, entries: &mut [Entry], player_won: &[u32], draws: u32) -> Vec<usize> {
    let mut data = core.data();
    apply_limits(&data.wins, def, entries, player_won);
    let drawn = core.random(|rng| draw::draw(entries, draws, || rng.unit()));
    for prize in drawn.iter().filter_map(|i| def.prizes.get(*i)) {
        if prize.limit_server > 0 {
            *data.wins.entry((def.id.clone(), prize.id.clone())).or_insert(0) += 1;
        }
    }
    drawn
}

/// Gives reserved wins back after an opening that did not happen.
fn release(core: &Core, def: &CrateDef, drawn: &[usize]) {
    let mut data = core.data();
    for prize in drawn.iter().filter_map(|i| def.prizes.get(*i)) {
        if let Some(count) = data.wins.get_mut(&(def.id.clone(), prize.id.clone())) {
            *count = count.saturating_sub(1);
        }
    }
}

/// A prize's name in the colour of its rarity, unless it brings its own.
#[must_use]
pub fn display_name(edition: &Edition, prize: &Prize) -> String {
    let amount = prize.items.first().map_or(1, |i| i.amount);
    let mut name = prize.name.clone();
    if name == title_case(&prize.icon.material) {
        // A prize named after its item: the client has that name in its own language.
        if !edition.code.starts_with("en")
            && let Some(key) = items::translation_key(&prize.icon.material)
        {
            name = format!("<lang:{key}>");
        }
        // `16× Bread`.
        if amount > 1 && prize.items.len() == 1 {
            name = format!("{amount}× {name}");
        }
    }
    match rarity::find(&edition.rarities, &prize.rarity) {
        Some(r) if !prize.name.starts_with('<') => format!("<{0}>{name}</{0}>", r.color),
        _ => name,
    }
}

/// Everything about a drawn prize, ready to hand out whatever happens to the files.
fn won(core: &Core, catalog: &Catalog, prize: &Prize, player: Uuid) -> Result<Won> {
    let mut stacks: Vec<ItemStack> = Vec::new();
    for spec in &prize.items {
        stacks.extend(items::stacks(spec)?);
    }
    let rarity = rarity::find(&catalog.settings.rarities, &prize.rarity);
    Ok(Won {
        prize: prize.id.clone(),
        name: display_name(catalog.default_edition(), prize),
        rarity: prize.rarity.clone(),
        announce: prize.announce.unwrap_or_else(|| rarity.is_some_and(|r| r.announce)),
        items: stacks.iter().map(ItemStack::to_nbt).collect::<Result<_>>()?,
        commands: prize
            .commands
            .iter()
            .map(|c| {
                booking::command(c, &text::uuid(player.to_u128()), |low, high| {
                    core.random(|rng| rng.between(low, high))
                })
            })
            .collect(),
    })
}

/// Takes the keys and records the prizes. `None` if it was refused; then nothing changed.
pub fn perform(
    core: &Core,
    ctx: &Ctx<'_>,
    player: Uuid,
    def: &CrateDef,
    request: Request,
) -> Result<Option<Pending>> {
    let catalog = core.catalog();
    let Request { via, mut draws, mut openings } = request;
    let free = matches!(via, Via::Free);
    let purse = if free { None } else { Some(keys_for(core, ctx, player, def, via)?) };
    if let Some((_, have)) = purse {
        let need = def.keys_per_open.saturating_mul(openings);
        if have < need {
            lacking(core, ctx, player, def, need, have)?;
            return Ok(None);
        }
    }
    let needed = if openings > 1 { 1 } else { def.most_stacks().min(36) };
    if wallet::free_slots(ctx, player)? < needed {
        let edition = core.edition(&catalog, player);
        refuse(edition, player, "no-free-slots", &[("slots", &needed.to_string())])?;
        return Ok(None);
    }
    let (mut entries, player_won) = entries(core, ctx, player, def)?;
    let drawn = reserve(core, def, &mut entries, &player_won, draws);
    let short = u32::try_from(drawn.len()).unwrap_or(0);
    if openings > 1 && short < openings {
        (openings, draws) = (short, short);
    }
    if drawn.is_empty() || short < draws {
        release(core, def, &drawn);
        let edition = core.edition(&catalog, player);
        let name = edition.find(&def.id).map_or(&def.name, |shown| &shown.name);
        refuse(edition, player, "no-prizes", &[("crate", name)])?;
        return Ok(None);
    }
    let paid = pay(core, ctx, player, def, purse.map(|p| p.0), &drawn, openings);
    match paid {
        Ok(Some(pending)) => Ok(Some(pending)),
        other => {
            release(core, def, &drawn);
            other
        }
    }
}

fn pay(
    core: &Core,
    ctx: &Ctx<'_>,
    player: Uuid,
    def: &CrateDef,
    purse: Option<Purse>,
    drawn: &[usize],
    openings: u32,
) -> Result<Option<Pending>> {
    let catalog = core.catalog();
    let prizes: Vec<&Prize> = drawn.iter().filter_map(|i| def.prizes.get(*i)).collect();
    // Built before the key is taken: an item that cannot be made costs nothing.
    let pending = Pending {
        crate_id: def.id.clone(),
        crate_name: def.name.clone(),
        won: prizes.iter().map(|p| won(core, &catalog, p, player)).collect::<Result<_>>()?,
        told: false,
    };
    let cost = def.keys_per_open.saturating_mul(openings);
    match purse {
        Some(Purse::Items) => {
            if !wallet::take_physical(core, ctx, player, &def.id, cost)? {
                return Ok(None);
            }
        }
        Some(Purse::Virtual) => {
            let balance = wallet::balance(ctx, player, &def.id)?;
            if balance < i64::from(cost) {
                return Ok(None);
            }
            wallet::set_balance(core, ctx, player, &def.id, balance - i64::from(cost))?;
        }
        None => {}
    }
    wallet::set_pending(ctx, player, Some(&pending))?;
    wallet::add_opened(core, ctx, player, &def.id, i64::from(openings))?;
    for prize in &prizes {
        if prize.limit_player > 0 {
            wallet::add_won(ctx, player, &def.id, &prize.id)?;
        }
    }
    if prizes.iter().any(|p| p.limit_server > 0) {
        core.save(DataFile::Wins);
    }
    Ok(Some(pending))
}

/// Tells a player that keys are missing, or that the ones carried are not valid.
pub fn lacking(core: &Core, ctx: &Ctx<'_>, player: Uuid, def: &CrateDef, need: u32, have: u32) -> Result<()> {
    let catalog = core.catalog();
    deliver::sound(ctx, &catalog, player, "minecraft:entity.villager.no", 1.0);
    let (need, have) = (need.to_string(), have.to_string());
    let edition = core.edition(&catalog, player);
    let shown: &CrateDef = edition.find(&def.id).map_or(def, |shown| shown);
    let values = [
        ("need", need.as_str()),
        ("have", have.as_str()),
        ("key", crate::game::keys::key_name(shown)),
        ("crate", shown.name.as_str()),
    ];
    let invalid = wallet::invalid_keys(core, ctx, player, &def.id)?;
    refuse(edition, player, if invalid { "key-invalid" } else { "no-key" }, &values)
}
