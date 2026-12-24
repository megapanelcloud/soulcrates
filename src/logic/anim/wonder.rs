//! The emptying menu and the reveal of a cosmic crate.

use super::{Cell, Filler, Frame, Pane, Timeline};
use crate::logic::random::Rng;

/// How many prizes leave in each step: 44 in all, fewer towards the end.
const BATCHES: [usize; 16] = [7, 6, 5, 5, 4, 4, 3, 2, 2, 1, 1, 1, 1, 1, 0, 1];
const CENTER: u32 = 22;

/// A random order of `items`.
fn shuffle<T>(items: &mut [T], rng: &mut Rng) {
    for i in (1..items.len()).rev() {
        items.swap(i, rng.below(i + 1));
    }
}

/// A menu full of prizes that empties until one is left.
pub fn wonder(winner: usize, filler: &mut Filler<'_>) -> Timeline {
    let survivor = u32::try_from(filler.rng.below(45)).unwrap_or(CENTER);
    let first: Vec<(u32, Cell)> =
        (0u32..45).map(|s| (s, Cell::Prize(if s == survivor { winner } else { filler.next() }))).collect();
    let mut leaving: Vec<u32> = (0u32..45).filter(|s| *s != survivor).collect();
    shuffle(&mut leaving, filler.rng);
    let mut leaving = leaving.into_iter();
    let mut frames = Vec::new();
    for (delay, batch) in [3, 3, 4, 4, 4, 5, 5, 6, 6, 7, 8, 9, 10, 12, 6, 14].into_iter().zip(BATCHES) {
        let cells: Vec<(u32, Cell)> =
            leaving.by_ref().take(batch).map(|s| (s, Cell::Pane(Pane::Dim))).collect();
        let tick = (!cells.is_empty()).then_some(0.8);
        frames.push(Frame { delay, cells, tick });
    }
    let mut win = vec![(survivor, Cell::Pane(Pane::Dim))];
    win.extend([12u32, 13, 14, 21, 23, 30, 31, 32].map(|s| (s, Cell::Pane(Pane::Win))));
    win.push((CENTER, Cell::Prize(winner)));
    frames.push(Frame { delay: 6, cells: win, tick: None });
    Timeline { rows: 5, first, frames }
}

/// The picked boxes shimmer, everything else goes dark and each box opens in turn.
pub fn cosmic_reveal(picked: &[u32], won: &[usize], rng: &mut Rng) -> Timeline {
    let first: Vec<(u32, Cell)> = (0u32..27)
        .map(|s| (s, if picked.contains(&s) { Cell::Box } else { Cell::Pane(Pane::Dim) }))
        .collect();
    let mut frames: Vec<Frame> = (0u32..12)
        .map(|step| {
            let cells = picked
                .iter()
                .map(|s| {
                    let color = u8::try_from(rng.below(4)).unwrap_or(0);
                    let cell = if step % 2 == 0 { Cell::Pane(Pane::Color(color)) } else { Cell::Box };
                    (*s, cell)
                })
                .collect();
            Frame {
                delay: 2 + step / 4,
                cells,
                tick: Some(0.8 + f32::from(u8::try_from(step).unwrap_or(0)) * 0.05),
            }
        })
        .collect();
    frames.push(Frame { delay: 4, cells: picked.iter().map(|s| (*s, Cell::Box)).collect(), tick: None });
    for (slot, prize) in picked.iter().zip(won) {
        frames.push(Frame { delay: 14, cells: vec![(*slot, Cell::Prize(*prize))], tick: Some(1.6) });
    }
    Timeline { rows: 3, first, frames }
}
