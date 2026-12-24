//! The spinning animations: the rolling strip, the single slot and the wheel.

use super::{Cell, Filler, Frame, Pane, Timeline, slowdown};

const CSGO_STEPS: u32 = 38;

/// A strip of prizes rolling from right to left past the pointer in the middle.
pub fn csgo(winner: usize, filler: &mut Filler<'_>) -> Timeline {
    let steps = CSGO_STEPS as usize;
    let mut strip: Vec<usize> = (0..steps + 9).map(|_| filler.next()).collect();
    if let Some(landing) = strip.get_mut(steps + 4) {
        *landing = winner;
    }
    let row = |offset: usize| {
        (0u32..9).zip(strip.iter().skip(offset)).map(|(i, p)| (9 + i, Cell::Prize(*p)))
    };
    let border = |pane| {
        (0u32..9).chain(18..27).map(move |slot| {
            let pane = if slot == 4 || slot == 22 { Pane::Pointer } else { pane };
            (slot, Cell::Pane(pane))
        })
    };
    let first = border(Pane::Frame).chain(row(0)).collect();
    let mut frames: Vec<Frame> = slowdown(CSGO_STEPS, 11)
        .into_iter()
        .enumerate()
        .map(|(i, delay)| Frame { delay, cells: row(i + 1).collect(), tick: Some(1.4) })
        .collect();
    frames.push(Frame { delay: 6, cells: border(Pane::Win).collect(), tick: None });
    Timeline { rows: 3, first, frames }
}

const ROULETTE_STEPS: u32 = 30;

/// One slot in the middle flickering through prizes, in a frame of changing colours.
pub fn roulette(winner: usize, filler: &mut Filler<'_>) -> Timeline {
    let ring = |step: u32| {
        (0u32..27).filter(|slot| *slot != 13).map(move |slot| {
            // Diagonal bands that move one step at a time.
            let color = u8::try_from((slot % 9 + slot / 9 + step) % 4).unwrap_or(0);
            (slot, Cell::Pane(Pane::Color(color)))
        })
    };
    let mut first: Vec<(u32, Cell)> = ring(0).collect();
    first.push((13, Cell::Prize(filler.next())));
    let mut frames = Vec::new();
    let mut last = usize::MAX;
    for (step, delay) in (1..).zip(slowdown(ROULETTE_STEPS, 12)) {
        let mut shown = if step == ROULETTE_STEPS { winner } else { filler.next() };
        // Twice the same prize would look like the spin stood still.
        for _ in 0..4 {
            if shown != last || step == ROULETTE_STEPS {
                break;
            }
            shown = filler.next();
        }
        last = shown;
        let mut cells: Vec<(u32, Cell)> = ring(step).collect();
        cells.push((13, Cell::Prize(shown)));
        frames.push(Frame { delay, cells, tick: Some(1.2) });
    }
    let win = (0u32..27).filter(|s| *s != 13).map(|s| (s, Cell::Pane(Pane::Win))).collect();
    frames.push(Frame { delay: 6, cells: win, tick: None });
    Timeline { rows: 3, first, frames }
}

/// The slots of the wheel, clockwise from the top left.
const RING: [u32; 16] = [2, 3, 4, 5, 6, 16, 25, 34, 42, 41, 40, 39, 38, 28, 19, 10];
const CENTER: u32 = 22;

/// A light running around a ring of prizes until it stops; the middle shows what it is on.
pub fn wheel(winner: usize, filler: &mut Filler<'_>) -> Timeline {
    let stop = filler.rng.below(RING.len());
    let mut prizes: Vec<usize> = RING.iter().map(|_| filler.next()).collect();
    if let Some(slot) = prizes.get_mut(stop) {
        *slot = winner;
    }
    let item = |i: usize| (RING[i % RING.len()], Cell::Prize(prizes[i % RING.len()]));
    let cursor = |i: usize| (RING[i % RING.len()], Cell::Pane(Pane::Cursor));
    let mut first: Vec<(u32, Cell)> = (0u32..45)
        .filter(|s| !RING.contains(s) && *s != CENTER)
        .map(|s| (s, Cell::Pane(Pane::Frame)))
        .collect();
    first.extend((0..RING.len()).map(item));
    first.extend([cursor(0), (CENTER, item(0).1)]);
    let steps = u32::try_from(RING.len() * 2 + stop).unwrap_or(32);
    let mut frames: Vec<Frame> = (1..)
        .zip(slowdown(steps, 9))
        .map(|(i, delay)| Frame {
            delay,
            cells: vec![item(i - 1), cursor(i), (CENTER, item(i).1)],
            tick: Some(1.0),
        })
        .collect();
    let mut win: Vec<(u32, Cell)> = (0..RING.len())
        .filter(|i| *i != stop)
        .map(|i| (RING[i], Cell::Pane(Pane::Dim)))
        .collect();
    win.push((RING[stop], Cell::Prize(winner)));
    win.extend([13u32, 21, 23, 31].map(|s| (s, Cell::Pane(Pane::Win))));
    frames.push(Frame { delay: 6, cells: win, tick: None });
    Timeline { rows: 5, first, frames }
}
