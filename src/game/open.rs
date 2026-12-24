//! Opening a crate: check, decide the prizes, take the keys, write down what is owed, and only
//! then animate.

use std::sync::Arc;
use std::time::{Duration, Instant};

use soulshale_plugin::abi::game_mode;
use soulshale_plugin::abi::players::player_flag;
use soulshale_plugin::prelude::*;
use soulshale_plugin::{BlockPos, ItemStack, Player, Uuid, scheduler};

use crate::game::{deliver, items, wallet};
use crate::logic::draw::{self, Entry};
use crate::logic::pending::{Pending, Won};
use crate::logic::rarity;
use crate::logic::spec::{Animation, CrateDef, Prize};
use crate::logic::text::{is_safe_name, title_case};
use crate::menus;
use crate::state::{Catalog, Core, id, lock};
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

fn refuse(catalog: &Catalog, player: Uuid, key: &str, values: &[(&str, &str)]) -> Result<()> {
    Player::new(player).send(catalog.lang.message(player, key, values))
}

/// Whether the player may start something now; tells why not.
pub fn ready(core: &Arc<Core>, ctx: &Ctx<'_>, player: Uuid, catalog: &Catalog) -> Result<bool> {
    let subject = Player::new(player);
    if !subject.has_permission("soulcrates.open")? {
        refuse(catalog, player, "no-permission", &[])?;
        return Ok(false);
    }
    if menus::is_opening(core, player) {
        refuse(catalog, player, "already-open", &[])?;
        return Ok(false);
    }
    // An earlier prize is handed out first, so only one is ever owed.
    if deliver::deliver(core, ctx, player, true)? == deliver::Outcome::Waiting {
        return Ok(false);
    }
    if !wallet::alive(ctx, player) || subject.info()?.game_mode == game_mode::SPECTATOR {
        refuse(catalog, player, "not-now", &[])?;
        return Ok(false);
    }
    Ok(true)
}

/// The pause between two uses of a quick crate.
const QUICK_PAUSE: Duration = Duration::from_millis(700);

/// Whether the player used a quick crate a moment ago; notes this use otherwise.
fn repeated(core: &Core, player: Uuid) -> bool {
    let now = Instant::now();
    let mut last = lock(&core.quick);
    let recent = last.get(&id(player)).is_some_and(|at| now.duration_since(*at) < QUICK_PAUSE);
    if !recent {
        last.insert(id(player), now);
    }
    recent
}

/// Opens a crate for a player. Runs on the player's owner.
pub fn open(core: &Arc<Core>, ctx: &Ctx<'_>, player: Uuid, crate_id: &str, via: Via) -> Result<()> {
    let catalog = core.catalog();
    let Some(def) = catalog.find(crate_id).cloned() else {
        return refuse(&catalog, player, "unknown-crate", &[("crate", crate_id)]);
    };
    // A held mouse button clicks again and again; without a menu nothing else would stop it.
    if def.animation == Animation::Quick && matches!(via, Via::Block(_)) && repeated(core, player) {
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
        let have = keys_for(ctx, player, &def, via)?.map_or(0, |(_, have)| have);
        openings = (have / def.keys_per_open).clamp(1, def.mass_open);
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
                crate::game::holograms::pop(ctx, player, pos, best)?;
            }
            deliver::deliver(core, ctx, player, true)?;
            Ok(())
        }
        // A free cosmic opening has no boxes to pick.
        Animation::Cosmic => menus::cosmic::reveal_free(core, ctx, player, def, pending),
        _ => menus::animation::spin(core, ctx, player, def, pending),
    }
}

/// Which keys pay, and how many the player has of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purse {
    /// Key items.
    Items,
    /// The balance.
    Virtual,
}

/// The keys that would pay an opening: the preferred kind if it is enough, else the other one,
/// else the fuller one.
pub fn keys_for(ctx: &Ctx<'_>, player: Uuid, def: &CrateDef, via: Via) -> Result<Option<(Purse, u32)>> {
    let items = wallet::physical(ctx, player, &def.id)?;
    let balance = u32::try_from(wallet::balance(ctx, player, &def.id)?).unwrap_or(u32::MAX);
    let mut order = [(Purse::Items, items), (Purse::Virtual, balance)];
    if !matches!(via, Via::Block(_)) {
        order.reverse();
    }
    let enough = order.iter().find(|(_, have)| *have >= def.keys_per_open);
    Ok(enough.or_else(|| order.iter().max_by_key(|(_, have)| *have)).copied())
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

/// The draw's view of every prize for this player.
pub fn entries(core: &Core, ctx: &Ctx<'_>, player: Uuid, def: &CrateDef) -> Result<Vec<Entry>> {
    let subject = Player::new(player);
    let safe_name = is_safe_name(&subject.name()?);
    let mut out = Vec::with_capacity(def.prizes.len());
    for prize in &def.prizes {
        let mut blocked = !prize.commands.is_empty() && !safe_name;
        if let Some(node) = &prize.blocked_permission {
            blocked |= subject.has_permission(node)?;
        }
        let mut left = None;
        if prize.limit_player > 0 {
            let won = wallet::won(ctx, player, &def.id, &prize.id)?;
            left = Some(prize.limit_player.saturating_sub(won));
        }
        out.push(Entry { weight: prize.weight, left, blocked });
    }
    apply_server_limits(&core.data().wins, def, &mut out);
    Ok(out)
}

fn apply_server_limits(wins: &crate::logic::spot::Wins, def: &CrateDef, entries: &mut [Entry]) {
    for (prize, entry) in def.prizes.iter().zip(entries) {
        if prize.limit_server > 0 {
            let won = wins.get(&(def.id.clone(), prize.id.clone())).copied().unwrap_or(0);
            let left = prize.limit_server.saturating_sub(won);
            entry.left = Some(entry.left.map_or(left, |l| l.min(left)));
        }
    }
}

/// Draws and counts server-limited wins in one step, so two players never win the last one.
fn reserve(core: &Core, def: &CrateDef, entries: &mut [Entry], draws: u32) -> Vec<usize> {
    let mut data = core.data();
    apply_server_limits(&data.wins, def, entries);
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

/// Fills `%player%` and `{random:low-high}` into a command.
fn command(core: &Core, line: &str, player: &str) -> String {
    let mut line = line.replace("%player%", player);
    while let Some(start) = line.find("{random:") {
        let Some(end) = line[start..].find('}').map(|i| i + start) else {
            break;
        };
        let range = line[start + 8..end].split_once('-');
        let range = range.and_then(|(a, b)| Some((a.trim().parse().ok()?, b.trim().parse().ok()?)));
        let (low, high) = range.unwrap_or((1, 1));
        let value = core.random(|rng| rng.between(low, high));
        line.replace_range(start..=end, &value.to_string());
    }
    line
}

/// A prize's name in the colour of its rarity, unless it brings its own.
#[must_use]
pub fn display_name(catalog: &Catalog, prize: &Prize) -> String {
    let amount = prize.items.first().map_or(1, |i| i.amount);
    let mut name = prize.name.clone();
    // `16× Bread` for a prize that is named after its item.
    if amount > 1 && prize.items.len() == 1 && name == title_case(&prize.icon.material) {
        name = format!("{amount}× {name}");
    }
    match rarity::find(&catalog.settings.rarities, &prize.rarity) {
        Some(r) if !name.starts_with('<') => format!("<{0}>{name}</{0}>", r.color),
        _ => name,
    }
}

/// Everything about a drawn prize, ready to hand out whatever happens to the files.
fn won(core: &Core, catalog: &Catalog, prize: &Prize, player: &str) -> Result<Won> {
    let mut stacks: Vec<ItemStack> = Vec::new();
    for spec in &prize.items {
        stacks.extend(items::stacks(spec)?);
    }
    let rarity = rarity::find(&catalog.settings.rarities, &prize.rarity);
    Ok(Won {
        prize: prize.id.clone(),
        name: display_name(catalog, prize),
        rarity: prize.rarity.clone(),
        announce: prize.announce.unwrap_or_else(|| rarity.is_some_and(|r| r.announce)),
        items: stacks.iter().map(ItemStack::to_nbt).collect::<Result<_>>()?,
        commands: prize.commands.iter().map(|c| command(core, c, player)).collect(),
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
    let purse = if matches!(via, Via::Free) { None } else { keys_for(ctx, player, def, via)? };
    if let Some((_, have)) = purse {
        let need = def.keys_per_open.saturating_mul(openings);
        if have < need {
            lacking(&catalog, ctx, player, def, need, have)?;
            return Ok(None);
        }
    }
    let needed = if openings > 1 { 1 } else { def.most_stacks().min(36) };
    if wallet::free_slots(ctx, player)? < needed {
        refuse(&catalog, player, "no-free-slots", &[("slots", &needed.to_string())])?;
        return Ok(None);
    }
    let mut entries = entries(core, ctx, player, def)?;
    let drawn = reserve(core, def, &mut entries, draws);
    let short = u32::try_from(drawn.len()).unwrap_or(0);
    if openings > 1 && short < openings {
        (openings, draws) = (short, short);
    }
    if drawn.is_empty() || short < draws {
        release(core, def, &drawn);
        refuse(&catalog, player, "no-prizes", &[("crate", &def.name)])?;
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
    let name = Player::new(player).name()?;
    let prizes: Vec<&Prize> = drawn.iter().filter_map(|i| def.prizes.get(*i)).collect();
    // Built before the key is taken: an item that cannot be made costs nothing.
    let pending = Pending {
        crate_id: def.id.clone(),
        crate_name: def.name.clone(),
        won: prizes.iter().map(|p| won(core, &catalog, p, &name)).collect::<Result<_>>()?,
    };
    let cost = def.keys_per_open.saturating_mul(openings);
    match purse {
        Some(Purse::Items) => {
            if !wallet::take_physical(ctx, player, &def.id, cost)? {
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

/// Tells a player that keys are missing.
pub fn lacking(
    catalog: &Catalog,
    ctx: &Ctx<'_>,
    player: Uuid,
    def: &CrateDef,
    need: u32,
    have: u32,
) -> Result<()> {
    deliver::sound(ctx, catalog, player, "minecraft:entity.villager.no", 1.0);
    let (need, have) = (need.to_string(), have.to_string());
    let values = [
        ("need", need.as_str()),
        ("have", have.as_str()),
        ("key", crate::game::keys::key_name(def)),
        ("crate", def.name.as_str()),
    ];
    refuse(catalog, player, "no-key", &values)
}
