//! Keys given to or taken from players who are offline, waiting for their next join.
//!
//! Every entry has a rising number. The player's data remembers the last number applied, so an
//! entry is never applied twice. It is only removed once the player's data on disk is known to
//! hold it (a later server run), so it is never lost either.

use std::collections::HashSet;
use std::fmt::Write as _;

/// Which keys an entry gives or takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The balance in the player's data.
    Virtual,
    /// Key items.
    Physical,
}

impl Kind {
    /// Its name in commands and files.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Kind::Virtual => "virtual",
            Kind::Physical => "physical",
        }
    }

    /// The kind with a name (`v`, `virtual`, `p`, `physical`).
    #[must_use]
    pub fn parse(text: &str) -> Option<Kind> {
        match text.to_ascii_lowercase().as_str() {
            "virtual" | "v" => Some(Kind::Virtual),
            "physical" | "p" => Some(Kind::Physical),
            _ => None,
        }
    }
}

/// One waiting change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Its number.
    pub id: i64,
    /// The player's UUID.
    pub player: u128,
    /// The crate.
    pub crate_id: String,
    /// Which keys.
    pub kind: Kind,
    /// Keys to add; negative to take.
    pub amount: i64,
}

/// All waiting changes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ledger {
    next: i64,
    entries: Vec<Entry>,
}

impl Ledger {
    /// Adds a change and returns its number. `now` is a clock in milliseconds: numbers keep
    /// rising even when the file was lost.
    pub fn add(&mut self, now: i64, player: u128, crate_id: &str, kind: Kind, amount: i64) -> i64 {
        self.next = self.next.saturating_add(1).max(now);
        let crate_id = crate_id.to_owned();
        self.entries.push(Entry { id: self.next, player, crate_id, kind, amount });
        self.next
    }

    /// Drops an entry that the player's file is known to hold.
    pub fn remove(&mut self, id: i64) {
        self.entries.retain(|e| e.id != id);
    }

    /// Gives an entry that could not be applied a new number, above everything the player's
    /// data may note next, so that it stays waiting.
    pub fn defer(&mut self, now: i64, id: i64) {
        let Some(at) = self.entries.iter().position(|e| e.id == id) else {
            return;
        };
        let mut entry = self.entries.remove(at);
        self.next = self.next.saturating_add(1).max(now);
        entry.id = self.next;
        self.entries.push(entry);
    }

    /// The changes of a player to apply now, after `seen`, the last number in its data. Entries
    /// its data already holds are dropped, unless this run applied them (they may not be on
    /// disk yet). Returns whether the ledger changed.
    pub fn take_for(
        &mut self,
        player: u128,
        seen: i64,
        applied_this_run: &HashSet<i64>,
    ) -> (Vec<Entry>, bool) {
        let before = self.entries.len();
        self.entries.retain(|e| e.player != player || e.id > seen || applied_this_run.contains(&e.id));
        let apply = self.entries.iter().filter(|e| e.player == player && e.id > seen).cloned().collect();
        (apply, self.entries.len() != before)
    }

    /// The virtual keys waiting for a player that its data does not hold yet.
    #[must_use]
    pub fn waiting(&self, player: u128, seen: i64, crate_id: &str) -> i64 {
        self.entries
            .iter()
            .filter(|e| {
                e.player == player && e.id > seen && e.kind == Kind::Virtual && e.crate_id == crate_id
            })
            .fold(0, |sum, e| sum.saturating_add(e.amount))
    }

    /// The file's content.
    #[must_use]
    pub fn write(&self) -> String {
        let mut out = format!("next {}\n", self.next);
        for e in &self.entries {
            let _ = writeln!(out, "{} {:032x} {} {} {}", e.id, e.player, e.crate_id, e.kind.name(), e.amount);
        }
        out
    }

    /// Reads the file; lines that cannot be read are returned as problems.
    #[must_use]
    pub fn read(text: &str) -> (Ledger, Vec<String>) {
        let mut ledger = Ledger::default();
        let mut problems = Vec::new();
        for line in text.lines().filter(|l| !l.trim().is_empty()) {
            if let Some(next) = line.strip_prefix("next ").and_then(|n| n.trim().parse().ok()) {
                ledger.next = ledger.next.max(next);
                continue;
            }
            match Ledger::entry(line) {
                Some(entry) => {
                    ledger.next = ledger.next.max(entry.id);
                    ledger.entries.push(entry);
                }
                None => problems.push(format!("unreadable line in the key ledger: {line}")),
            }
        }
        (ledger, problems)
    }

    fn entry(line: &str) -> Option<Entry> {
        let mut parts = line.split_whitespace();
        let entry = Entry {
            id: parts.next()?.parse().ok()?,
            player: u128::from_str_radix(parts.next()?, 16).ok()?,
            crate_id: parts.next()?.to_owned(),
            kind: Kind::parse(parts.next()?)?,
            amount: parts.next()?.parse().ok()?,
        };
        parts.next().is_none().then_some(entry)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_apply_once_and_leave_when_saved() {
        let mut ledger = Ledger::default();
        ledger.add(100, 1, "vote", Kind::Virtual, 3);
        ledger.add(100, 2, "vote", Kind::Physical, 1);
        let mut applied = HashSet::new();
        let (first, changed) = ledger.take_for(1, 0, &applied);
        assert_eq!((first.len(), changed), (1, false));
        let id = first[0].id;
        applied.insert(id);
        // A rejoin in the same run: already held by the data, not dropped yet.
        let (again, changed) = ledger.take_for(1, id, &applied);
        assert!(again.is_empty() && !changed);
        // The data lost it (never saved): it is applied again.
        assert_eq!(ledger.take_for(1, 0, &applied).0.len(), 1);
        // After a restart the data on disk holds it: the entry goes.
        let (none, changed) = ledger.take_for(1, id, &HashSet::new());
        assert!(none.is_empty() && changed);
        assert_eq!(ledger.waiting(1, 0, "vote"), 0);
        assert_eq!(ledger.waiting(2, 0, "vote"), 0, "physical keys are no balance");
    }

    #[test]
    fn a_deferred_entry_outlives_later_ones_and_they_never_apply_twice() {
        let mut ledger = Ledger::default();
        ledger.add(10, 1, "later", Kind::Virtual, 7);
        ledger.add(11, 1, "vote", Kind::Virtual, 1);
        let applied = HashSet::new();
        let (first, _) = ledger.take_for(1, 0, &applied);
        // The first cannot be applied, the second is.
        ledger.defer(12, first[0].id);
        let seen = first[1].id;
        // After a restart: the applied one goes, the deferred one comes again.
        let (mut ledger, problems) = Ledger::read(&ledger.write());
        assert!(problems.is_empty());
        let (next, changed) = ledger.take_for(1, seen, &applied);
        assert!(changed);
        assert_eq!((next.len(), next[0].crate_id.as_str(), next[0].amount), (1, "later", 7));
        assert_eq!(ledger.waiting(1, seen, "later"), 7);
        assert_eq!(ledger.waiting(1, seen, "vote"), 0);
    }

    #[test]
    fn a_confirmed_entry_leaves_and_its_number_is_not_used_again() {
        let mut ledger = Ledger::default();
        let first = ledger.add(10, 1, "vote", Kind::Virtual, 1);
        let second = ledger.add(10, 1, "vote", Kind::Virtual, 2);
        ledger.remove(first);
        assert_eq!(ledger.waiting(1, 0, "vote"), 2);
        ledger.remove(second);
        let (mut read, _) = Ledger::read(&ledger.write());
        assert!(read.add(1, 1, "vote", Kind::Virtual, 1) > second);
    }

    #[test]
    fn the_file_round_trips_and_numbers_never_repeat() {
        let mut ledger = Ledger::default();
        ledger.add(5, 7, "cosmic", Kind::Virtual, -2);
        ledger.add(5, 7, "cosmic", Kind::Virtual, 9);
        let (read, problems) = Ledger::read(&ledger.write());
        assert_eq!(read, ledger);
        assert!(problems.is_empty());
        assert_eq!(read.waiting(7, 0, "cosmic"), 7);
        assert_eq!(read.entries[1].id, 6);
        assert_eq!(Ledger::read("garbage here\n").1.len(), 1);
    }
}
