//! What waits for a player's data to reach the disk, such as keys on their way or prize
//! commands. Whoever takes an entry out of the list finishes it, so that happens exactly once.

/// One transfer of virtual keys.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Flight {
    /// The sender.
    pub from: u128,
    /// The number the sender's data holds once the keys have left it.
    pub mark: i64,
    /// The receiver.
    pub to: u128,
    /// The crate.
    pub crate_id: String,
    /// How many virtual keys.
    pub amount: u32,
    /// The sender's name, for the receiver.
    pub sender: String,
}

/// All entries that wait, each under its player and the number that player's data holds.
#[derive(Debug)]
pub struct Flights<T>(Vec<(u128, i64, T)>);

impl<T> Default for Flights<T> {
    fn default() -> Self {
        Flights(Vec::new())
    }
}

impl<T> Flights<T> {
    /// Notes an entry.
    pub fn add(&mut self, player: u128, mark: i64, entry: T) {
        self.0.push((player, mark, entry));
    }

    /// Takes an entry to finish it; `None` if that was already done.
    pub fn take(&mut self, player: u128, mark: i64) -> Option<T> {
        let at = self.0.iter().position(|(p, m, _)| *p == player && *m == mark)?;
        Some(self.0.remove(at).2)
    }

    /// Takes all of one player, oldest first.
    pub fn take_all(&mut self, player: u128) -> Vec<T> {
        let (taken, kept) = std::mem::take(&mut self.0).into_iter().partition(|(p, ..)| *p == player);
        self.0 = kept;
        let taken: Vec<(u128, i64, T)> = taken;
        taken.into_iter().map(|(.., entry)| entry).collect()
    }

    /// Takes all of them, with their players.
    pub fn drain(&mut self) -> Vec<(u128, T)> {
        std::mem::take(&mut self.0).into_iter().map(|(player, _, entry)| (player, entry)).collect()
    }
}

/// The mark of a player's next entry: above the one their data holds. `now` is a clock in
/// milliseconds.
#[must_use]
pub fn next_mark(previous: i64, now: i64) -> i64 {
    previous.saturating_add(1).max(now)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entry_is_finished_only_once() {
        let mut flights = Flights::default();
        flights.add(1, 10, 'a');
        flights.add(2, 10, 'b');
        flights.add(1, 11, 'c');
        flights.add(1, 12, 'd');
        assert_eq!(flights.take(1, 11), Some('c'));
        assert_eq!(flights.take(1, 11), None);
        assert_eq!(flights.take_all(1), vec!['a', 'd']);
        assert_eq!(flights.take(1, 10), None, "taken ones are gone");
        assert_eq!(flights.drain(), vec![(2, 'b')]);
        assert_eq!(flights.take(2, 10), None, "drained ones are gone");
    }

    #[test]
    fn marks_rise_even_when_the_clock_does_not() {
        assert_eq!(next_mark(0, 500), 500);
        assert_eq!(next_mark(500, 500), 501);
        assert_eq!(next_mark(900, 500), 901);
    }
}
