//! Which keys pay an opening, how many openings they buy and what limits leave of a prize.

/// Which keys pay.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purse {
    /// Key items.
    Items,
    /// The balance.
    Virtual,
}

/// The keys that would pay an opening, with how many there are: the preferred kind if it is
/// enough, else the other one, else the fuller one. A crate block prefers key items, every
/// other way the balance. Both kinds are never mixed.
#[must_use]
pub fn purse(items: u32, balance: u32, at_block: bool, need: u32) -> (Purse, u32) {
    let (first, second) = ((Purse::Items, items), (Purse::Virtual, balance));
    let (preferred, other) = if at_block { (first, second) } else { (second, first) };
    if preferred.1 >= need || (other.1 < need && preferred.1 >= other.1) { preferred } else { other }
}

/// How many openings a sneaking player gets at once: what the keys pay for, at most `most` and
/// at least one, so that too few keys are reported as such.
#[must_use]
pub fn openings(have: u32, per_opening: u32, most: u32) -> u32 {
    (have / per_opening.max(1)).clamp(1, most.max(1))
}

/// How many keys can be taken of a balance.
#[must_use]
pub fn takeable(balance: i64, wanted: u32) -> u32 {
    u32::try_from(balance.clamp(0, i64::from(wanted))).unwrap_or(0)
}

/// Whose limit counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    /// The player's own.
    Player,
    /// The one everybody shares.
    Server,
}

/// The tighter of a prize's two limits and how often it can still be won by it. A limit of 0
/// is none; on a tie the player's own counts.
#[must_use]
pub fn binding(
    limit_player: u32,
    player_won: u32,
    limit_server: u32,
    server_won: u32,
) -> Option<(Scope, u32)> {
    let of = |scope, limit: u32, won: u32| (limit > 0).then(|| (scope, limit.saturating_sub(won)));
    let own = of(Scope::Player, limit_player, player_won);
    let shared = of(Scope::Server, limit_server, server_won);
    [own, shared].into_iter().flatten().min_by_key(|(_, left)| *left)
}

/// How often a prize can still be won.
#[must_use]
pub fn left(limit_player: u32, player_won: u32, limit_server: u32, server_won: u32) -> Option<u32> {
    binding(limit_player, player_won, limit_server, server_won).map(|(_, left)| left)
}

/// Fills `%player%` (the UUID: a name could be a selector) and `{random:low-high}` into a
/// command. `between` draws a number.
pub fn command(line: &str, player: &str, mut between: impl FnMut(i64, i64) -> i64) -> String {
    let mut rest = line.replace("%player%", player);
    let mut out = String::with_capacity(rest.len());
    while let Some((before, after)) = rest.split_once("{random:") {
        let Some((range, tail)) = after.split_once('}') else {
            break;
        };
        let bounds = range.split_once('-');
        let bounds = bounds.and_then(|(a, b)| Some((a.trim().parse().ok()?, b.trim().parse().ok()?)));
        let (low, high) = bounds.unwrap_or((1, 1));
        out.push_str(before);
        out.push_str(&between(low, high).to_string());
        rest = tail.to_owned();
    }
    out + &rest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_takes_the_item_first_and_a_menu_the_balance() {
        assert_eq!(purse(2, 5, true, 1), (Purse::Items, 2));
        assert_eq!(purse(2, 5, false, 1), (Purse::Virtual, 5));
        assert_eq!(purse(0, 5, true, 1), (Purse::Virtual, 5));
        assert_eq!(purse(2, 0, false, 1), (Purse::Items, 2));
    }

    #[test]
    fn the_kinds_are_never_added_up() {
        // Two items and one virtual key do not pay for three.
        assert_eq!(purse(2, 1, true, 3), (Purse::Items, 2));
        assert_eq!(purse(1, 2, true, 3), (Purse::Virtual, 2));
        assert_eq!(purse(2, 2, false, 3), (Purse::Virtual, 2));
        assert_eq!(purse(1, 3, true, 3), (Purse::Virtual, 3));
        assert_eq!(purse(0, 0, true, 1), (Purse::Items, 0));
    }

    #[test]
    fn a_batch_is_what_the_keys_pay_for() {
        assert_eq!(openings(25, 1, 10), 10);
        assert_eq!(openings(7, 2, 10), 3);
        assert_eq!(openings(0, 1, 10), 1);
        assert_eq!(openings(5, 0, 0), 1);
    }

    #[test]
    fn a_balance_never_goes_below_zero() {
        assert_eq!(takeable(5, 3), 3);
        assert_eq!(takeable(2, 3), 2);
        assert_eq!(takeable(0, 3), 0);
        assert_eq!(takeable(-4, 3), 0);
    }

    #[test]
    fn the_tighter_limit_counts() {
        assert_eq!(left(0, 7, 0, 7), None);
        assert_eq!(left(1, 0, 0, 0), Some(1));
        assert_eq!(left(1, 2, 0, 0), Some(0));
        assert_eq!(left(3, 0, 10, 9), Some(1));
        assert_eq!(left(2, 1, 10, 0), Some(1));
        assert_eq!(binding(5, 0, 10, 9), Some((Scope::Server, 1)));
        assert_eq!(binding(2, 1, 10, 0), Some((Scope::Player, 1)));
        assert_eq!(binding(1, 0, 1, 0), Some((Scope::Player, 1)));
    }

    #[test]
    fn commands_get_the_player_and_numbers() {
        assert_eq!(command("give %player% stone", "Steve", |_, _| 0), "give Steve stone");
        let filled = command("a {random:2-5} b {random: 7 - 7 } c", "x", |low, high| low * 10 + high);
        assert_eq!(filled, "a 25 b 77 c");
        assert_eq!(command("{random:nonsense}!", "x", |low, _| low), "1!");
        assert_eq!(command("open {random:1-2", "x", |_, _| 9), "open {random:1-2");
    }
}
