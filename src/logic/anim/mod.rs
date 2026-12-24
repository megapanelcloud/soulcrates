//! Opening animations as ready-made timelines. The prize is decided before a timeline is built,
//! and every timeline ends showing it, so the animation can be skipped at any moment without
//! changing anything.

use crate::logic::random::Rng;

mod reel;
mod wonder;

pub use reel::{csgo, roulette, wheel};
pub use wonder::{cosmic_reveal, wonder};

/// A decoration pane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pane {
    /// The quiet background.
    Frame,
    /// Marks where the prize lands.
    Pointer,
    /// The light running around the wheel.
    Cursor,
    /// Out of the running.
    Dim,
    /// The colour of the won prize's rarity.
    Win,
    /// One of the changing colours, by number.
    Color(u8),
}

/// What a slot shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cell {
    /// A prize, by its position in the crate.
    Prize(usize),
    /// A pane.
    Pane(Pane),
    /// A closed mystery box of a cosmic crate.
    Box,
}

/// One step of an animation.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Frame {
    /// Ticks to wait before showing it.
    pub delay: u32,
    /// The slots that change.
    pub cells: Vec<(u32, Cell)>,
    /// The pitch of the tick sound, if it makes one.
    pub tick: Option<f32>,
}

/// A whole animation.
#[derive(Clone, Debug, PartialEq)]
pub struct Timeline {
    /// Rows of the menu.
    pub rows: u32,
    /// What the menu shows when it opens.
    pub first: Vec<(u32, Cell)>,
    /// The steps; the last one is the win.
    pub frames: Vec<Frame>,
}

impl Timeline {
    /// The ticks it takes.
    #[must_use]
    pub fn ticks(&self) -> u32 {
        self.frames.iter().map(|f| f.delay).sum()
    }
}

/// Picks the prizes that only pass by. It draws by weight, so what rolls past looks like the
/// real odds.
pub struct Filler<'a> {
    /// The weights of all prizes.
    pub entries: &'a [crate::logic::draw::Entry],
    /// The random generator.
    pub rng: &'a mut Rng,
}

impl Filler<'_> {
    fn next(&mut self) -> usize {
        let roll = self.rng.unit();
        crate::logic::draw::pick(self.entries, roll).unwrap_or(0)
    }
}

/// Delays of a spin that starts fast and runs out: `steps` values that never fall.
fn slowdown(steps: u32, slowest: u32) -> Vec<u32> {
    let last = f64::from(steps.saturating_sub(1).max(1));
    (0..steps)
        .map(|i| {
            let t = f64::from(i) / last;
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "small")]
            let extra = (t * t * t * f64::from(slowest.saturating_sub(1))).round() as u32;
            1 + extra
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;
    use crate::logic::draw::Entry;

    fn replay(timeline: &Timeline) -> HashMap<u32, Cell> {
        let mut shown: HashMap<u32, Cell> = timeline.first.iter().copied().collect();
        for frame in &timeline.frames {
            shown.extend(frame.cells.iter().copied());
        }
        shown
    }

    #[test]
    fn a_spin_only_slows_down() {
        let delays = slowdown(40, 10);
        assert_eq!((delays.len(), delays[0], delays[39]), (40, 1, 10));
        assert!(delays.windows(2).all(|w| w[0] <= w[1]));
        assert_eq!(slowdown(1, 5), [1]);
    }

    #[test]
    fn every_animation_ends_on_the_won_prize() {
        let entries = [Entry { weight: 1.0, left: None, blocked: false }; 6];
        for seed in 0..200 {
            let winner = (seed % 6) as usize;
            let mut rng = Rng::seeded(seed);
            type Build = fn(usize, &mut Filler<'_>) -> Timeline;
            let builds: [(Build, u32); 4] = [(csgo, 13), (roulette, 13), (wheel, 22), (wonder, 22)];
            for (build, slot) in builds {
                let timeline = build(winner, &mut Filler { entries: &entries, rng: &mut rng });
                let shown = replay(&timeline);
                assert_eq!(shown[&slot], Cell::Prize(winner));
                assert!(shown.keys().all(|s| *s < timeline.rows * 9));
                assert!(shown.contains_key(&0), "slot 0 marks the menu");
                assert!((40..=260).contains(&timeline.ticks()), "{}", timeline.ticks());
            }
        }
    }

    #[test]
    fn the_wheel_cursor_stops_on_the_prize() {
        let entries = [Entry { weight: 1.0, left: None, blocked: false }; 3];
        let mut rng = Rng::seeded(3);
        let timeline = wheel(2, &mut Filler { entries: &entries, rng: &mut rng });
        let shown = replay(&timeline);
        let ring_prizes = shown.iter().filter(|(s, c)| **s != 22 && matches!(c, Cell::Prize(_)));
        let ring: Vec<_> = ring_prizes.collect();
        assert_eq!(ring.len(), 1);
        assert_eq!(*ring[0].1, Cell::Prize(2));
    }

    #[test]
    fn cosmic_reveals_every_picked_box() {
        let mut rng = Rng::seeded(9);
        let picked = [2, 13, 26];
        let timeline = cosmic_reveal(&picked, &[5, 1, 4], &mut rng);
        let shown = replay(&timeline);
        assert_eq!(shown[&2], Cell::Prize(5));
        assert_eq!(shown[&13], Cell::Prize(1));
        assert_eq!(shown[&26], Cell::Prize(4));
        assert!(shown.iter().filter(|(s, _)| !picked.contains(s)).all(|(_, c)| matches!(c, Cell::Pane(_))));
    }
}
