//! Where crate blocks stand and how often limited prizes were won, with their file formats.

use std::collections::BTreeMap;
use std::fmt::Write as _;

/// A block that is a crate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spot {
    /// The crate.
    pub crate_id: String,
    /// The world's dimension key.
    pub world: String,
    /// The block.
    pub pos: (i32, i32, i32),
}

/// Writes one `crate x y z world` line per block.
#[must_use]
pub fn write_spots(spots: &[Spot]) -> String {
    let mut out = "# crate x y z world\n".to_owned();
    for s in spots {
        let _ = writeln!(out, "{} {} {} {} {}", s.crate_id, s.pos.0, s.pos.1, s.pos.2, s.world);
    }
    out
}

/// Reads the lines; broken ones are returned as problems.
#[must_use]
pub fn read_spots(text: &str) -> (Vec<Spot>, Vec<String>) {
    let mut spots = Vec::new();
    let mut problems = Vec::new();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let mut parts = line.splitn(5, ' ');
        let spot = (|| {
            let crate_id = parts.next()?.to_owned();
            let mut number = || parts.next()?.parse().ok();
            let pos = (number()?, number()?, number()?);
            Some(Spot { crate_id, pos, world: parts.next()?.to_owned() })
        })();
        match spot {
            Some(spot) => spots.push(spot),
            None => problems.push(format!("unreadable crate location: {line}")),
        }
    }
    (spots, problems)
}

/// Wins of limited prizes by crate and prize.
pub type Wins = BTreeMap<(String, String), u32>;

/// Writes one `crate prize count` line per prize.
#[must_use]
pub fn write_wins(wins: &Wins) -> String {
    let mut out = String::new();
    for ((crate_id, prize), count) in wins {
        let _ = writeln!(out, "{crate_id} {prize} {count}");
    }
    out
}

/// Reads the lines, ignoring broken ones.
#[must_use]
pub fn read_wins(text: &str) -> Wins {
    text.lines()
        .filter_map(|line| {
            let mut parts = line.split_whitespace();
            let key = (parts.next()?.to_owned(), parts.next()?.to_owned());
            Some((key, parts.next()?.parse().ok()?))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_round_trip() {
        let spots = vec![Spot { crate_id: "a".into(), world: "my world".into(), pos: (1, -60, 3) }];
        assert_eq!(read_spots(&write_spots(&spots)), (spots, vec![]));
        assert_eq!(read_spots("a 1 2\n").1.len(), 1);
        let wins = Wins::from([(("a".into(), "b".into()), 3)]);
        assert_eq!(read_wins(&write_wins(&wins)), wins);
    }
}
