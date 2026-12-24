//! The weighted draw and the chances that menus show. Both read the same list of weights, so the
//! shown chances are the real ones.

/// One prize as the draw sees it.
#[derive(Clone, Copy, Debug)]
pub struct Entry {
    /// Its weight; 0 or less is never drawn.
    pub weight: f64,
    /// How often it can still be won; `None` for no limit.
    pub left: Option<u32>,
    /// Whether this player is excluded from it.
    pub blocked: bool,
}

impl Entry {
    /// Whether it can be drawn now.
    #[must_use]
    pub fn open(&self) -> bool {
        self.weight.is_finite() && self.weight > 0.0 && !self.blocked && self.left != Some(0)
    }
}

/// The total weight of the prizes that can be drawn.
fn total(entries: &[Entry]) -> f64 {
    entries.iter().filter(|e| e.open()).map(|e| e.weight).sum()
}

/// The chance of every prize in percent (0 for those that cannot be drawn).
#[must_use]
pub fn chances(entries: &[Entry]) -> Vec<f64> {
    let total = total(entries);
    entries
        .iter()
        .map(|e| if e.open() && total > 0.0 { e.weight / total * 100.0 } else { 0.0 })
        .collect()
}

/// The prize a roll in `[0, 1)` lands on, `None` when nothing can be drawn.
#[must_use]
pub fn pick(entries: &[Entry], roll: f64) -> Option<usize> {
    let mut target = roll * total(entries);
    let mut last = None;
    for (index, entry) in entries.iter().enumerate().filter(|(_, e)| e.open()) {
        last = Some(index);
        target -= entry.weight;
        if target < 0.0 {
            break;
        }
    }
    last
}

/// Draws `count` prizes one after the other, using up the limits, so that a batch never gives
/// more of a limited prize than is left. Ends early when nothing can be drawn any more.
pub fn draw(entries: &mut [Entry], count: u32, mut roll: impl FnMut() -> f64) -> Vec<usize> {
    let mut won = Vec::new();
    for _ in 0..count {
        let Some(index) = pick(entries, roll()) else {
            break;
        };
        if let Some(entry) = entries.get_mut(index) {
            entry.left = entry.left.map(|left| left.saturating_sub(1));
        }
        won.push(index);
    }
    won
}

/// A chance for players: `12.5%`, `0.04%`, `33%`. Never `0%` for something that can be won.
#[must_use]
pub fn percent(chance: f64) -> String {
    if chance <= 0.0 {
        return "0%".to_owned();
    }
    if chance < 0.01 {
        return "<0.01%".to_owned();
    }
    let text = if chance < 1.0 { format!("{chance:.2}") } else { format!("{chance:.1}") };
    let text = text.trim_end_matches('0').trim_end_matches('.');
    format!("{text}%")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::random::Rng;

    fn entry(weight: f64) -> Entry {
        Entry { weight, left: None, blocked: false }
    }

    #[test]
    fn shown_chances_match_the_distribution() {
        let entries = [
            entry(50.0),
            entry(30.0),
            entry(15.0),
            entry(4.5),
            entry(0.5),
            Entry { weight: 100.0, left: Some(0), blocked: false },
            Entry { weight: 100.0, left: None, blocked: true },
            entry(0.0),
        ];
        let shown = chances(&entries);
        assert!((shown.iter().sum::<f64>() - 100.0).abs() < 1e-9);
        // Evenly spread rolls: every prize gets exactly its share.
        let rolls = 1_000_000u32;
        let mut hits = [0u32; 8];
        for i in 0..rolls {
            let roll = (f64::from(i) + 0.5) / f64::from(rolls);
            hits[pick(&entries, roll).unwrap()] += 1;
        }
        for (hit, chance) in hits.iter().zip(&shown) {
            assert!((f64::from(*hit) / f64::from(rolls) * 100.0 - chance).abs() < 0.001);
        }
        // And real random numbers come close.
        let mut rng = Rng::seeded(42);
        let mut hits = [0u32; 8];
        for _ in 0..rolls {
            hits[pick(&entries, rng.unit()).unwrap()] += 1;
        }
        for (hit, chance) in hits.iter().zip(&shown) {
            assert!((f64::from(*hit) / f64::from(rolls) * 100.0 - chance).abs() < 0.2);
        }
    }

    #[test]
    fn the_edges_of_a_roll_hit_prizes() {
        let entries = [entry(1.0), entry(1.0)];
        assert_eq!(pick(&entries, 0.0), Some(0));
        assert_eq!(pick(&entries, 0.999_999_999), Some(1));
        assert_eq!(pick(&entries, 1.0), Some(1));
        assert_eq!(pick(&[], 0.5), None);
        assert_eq!(pick(&[entry(0.0)], 0.5), None);
    }

    #[test]
    fn a_batch_respects_limits() {
        let mut entries = [Entry { weight: 1000.0, left: Some(2), blocked: false }, entry(1.0)];
        let mut rng = Rng::seeded(7);
        let won = draw(&mut entries, 10, || rng.unit());
        assert_eq!(won.len(), 10);
        assert_eq!(won.iter().filter(|i| **i == 0).count(), 2);
        let mut limited = [Entry { weight: 1.0, left: Some(3), blocked: false }];
        assert_eq!(draw(&mut limited, 10, || 0.5).len(), 3);
    }

    #[test]
    fn percentages_read_well() {
        assert_eq!(percent(50.0), "50%");
        assert_eq!(percent(12.45), "12.4%");
        assert_eq!(percent(0.5), "0.5%");
        assert_eq!(percent(0.04), "0.04%");
        assert_eq!(percent(0.001), "<0.01%");
        assert_eq!(percent(0.0), "0%");
    }
}
