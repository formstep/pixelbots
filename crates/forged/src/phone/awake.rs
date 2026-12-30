//! Whether the Mac slept, seen from a timer that comes late by the wall
//! clock (docs/spec-relay.md §3.4): timers stand still while it sleeps, and
//! the wall clock goes on.
//!
//! It has no clock and no timer of its own. A wall clock that's set forward
//! looks the same, and costs a new connection.

use jiff::Timestamp;
use std::time::Duration;
use tokio::time::Instant;

/// How often it's asked at least.
const EVERY: Duration = Duration::from_secs(5);
/// How late a timer may be on a Mac that's awake, but busy.
pub(super) const LATE: Duration = Duration::from_secs(10);

#[derive(Debug)]
pub(super) struct Awake {
    /// When it was last asked, by the timers and by the wall clock.
    timers: Instant,
    clock: Timestamp,
    /// More than this much later by the wall clock, the Mac slept.
    late: Duration,
}

impl Awake {
    pub(super) fn new(timers: Instant, clock: Timestamp, late: Duration) -> Self {
        Self {
            timers,
            clock,
            late,
        }
    }

    /// How long the Mac slept since this was last asked, if it did.
    pub(super) fn slept(&mut self, timers: Instant, clock: Timestamp) -> Option<Duration> {
        let by_timers = timers.duration_since(self.timers);
        let by_clock = clock.duration_since(self.clock);
        (self.timers, self.clock) = (timers, clock);
        // Set back, it says nothing.
        let by_clock = Duration::try_from(by_clock).ok()?;
        by_clock
            .checked_sub(by_timers)
            .filter(|late| *late > self.late)
    }

    /// When to ask again at the latest.
    pub(super) fn next(&self) -> Instant {
        self.timers + EVERY
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mac_slept_if_the_clock_went_on_without_the_timers() {
        let start = Instant::now();
        let timers = |second| start + Duration::from_secs(second);
        let clock = |second| Timestamp::from_second(second).unwrap();
        let mut awake = Awake::new(timers(0), clock(0), LATE);
        let mut asked = |by_timers, by_clock| awake.slept(timers(by_timers), clock(by_clock));
        assert_eq!(asked(3600, 3600), None, "long awake");
        assert_eq!(asked(3605, 3615), None, "10 seconds late");
        assert_eq!(asked(3610, 3631), Some(Duration::from_secs(11)));
        assert_eq!(asked(3615, 3636), None, "it's said once");
        assert_eq!(asked(3620, 36), None, "the clock was set back");
        assert_eq!(asked(3625, 41), None, "and goes on from there");
        assert_eq!(asked(3630, 3646), Some(Duration::from_secs(3600)));
    }
}
