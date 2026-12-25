//! Transfers on their way: the keys have left the sender, the receiver does not have them yet.
//! Whoever takes a transfer out of the list finishes it, so that happens exactly once.

/// One transfer.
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

/// All transfers on their way.
#[derive(Debug, Default)]
pub struct Flights(Vec<Flight>);

impl Flights {
    /// Notes a transfer.
    pub fn add(&mut self, flight: Flight) {
        self.0.push(flight);
    }

    /// Takes a transfer to finish it; `None` if that was already done.
    pub fn take(&mut self, from: u128, mark: i64) -> Option<Flight> {
        let at = self.0.iter().position(|f| f.from == from && f.mark == mark)?;
        Some(self.0.swap_remove(at))
    }

    /// Takes all of them.
    pub fn drain(&mut self) -> Vec<Flight> {
        std::mem::take(&mut self.0)
    }
}

/// The mark of a sender's next transfer: above the one its data holds. `now` is a clock in
/// milliseconds.
#[must_use]
pub fn next_mark(previous: i64, now: i64) -> i64 {
    previous.saturating_add(1).max(now)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flight(from: u128, mark: i64) -> Flight {
        Flight { from, mark, to: 9, crate_id: "vote".into(), amount: 1, sender: "a".into() }
    }

    #[test]
    fn a_transfer_is_finished_only_once() {
        let mut flights = Flights::default();
        flights.add(flight(1, 10));
        flights.add(flight(2, 10));
        flights.add(flight(1, 11));
        assert_eq!(flights.take(1, 10), Some(flight(1, 10)));
        assert_eq!(flights.take(1, 10), None);
        assert_eq!(flights.drain().len(), 2);
        assert_eq!(flights.take(2, 10), None, "drained ones are gone");
    }

    #[test]
    fn marks_rise_even_when_the_clock_does_not() {
        assert_eq!(next_mark(0, 500), 500);
        assert_eq!(next_mark(500, 500), 501);
        assert_eq!(next_mark(900, 500), 901);
    }
}
