//! The test Mac's clock, independent of the host's date and time of day.

use forge_core::{Clock, SystemClock};
use std::path::PathBuf;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::{Duration, Instant};

// 2026-01-01 at noon UTC: away from the scenarios' nightly schedules and
// minute 30 of each hour. Only elapsed time and explicit sleeps move it.
const START_MS: i64 = 1_767_268_800_000;

/// A ticking clock that can jump ahead as a Mac's does when it wakes:
/// timers didn't go on meanwhile. It keeps its time across daemon restarts.
#[derive(Debug)]
pub struct Ahead {
    started: Instant,
    slept: AtomicI64,
    sessions: tempfile::TempDir,
}

impl Default for Ahead {
    fn default() -> Self {
        let clock = Self {
            started: Instant::now(),
            slept: AtomicI64::new(0),
            sessions: tempfile::tempdir().expect("the fake sessions' clock"),
        };
        clock.tell_sessions();
        clock
    }
}

impl Ahead {
    pub fn sleep(&self, time: Duration) {
        let ms = i64::try_from(time.as_millis()).expect("a short sleep");
        self.slept.fetch_add(ms, Ordering::SeqCst);
        self.tell_sessions();
    }

    /// The fake Claude Code reads this offset for its limit-reset times.
    pub fn for_sessions(&self) -> PathBuf {
        self.sessions.path().join("offset-ms")
    }

    fn tell_sessions(&self) {
        // Only the external fake uses the wall clock. Publish by rename so
        // it never reads a partially written offset while a test sleeps.
        let offset = self.now_ms() - SystemClock.now_ms();
        let next = self.sessions.path().join("next");
        std::fs::write(&next, offset.to_string()).expect("write the fake clock");
        std::fs::rename(next, self.for_sessions()).expect("publish the fake clock");
    }
}

impl Clock for Ahead {
    fn now_ms(&self) -> i64 {
        let elapsed = i64::try_from(self.started.elapsed().as_millis()).expect("a short scenario");
        START_MS + elapsed + self.slept.load(Ordering::SeqCst)
    }
}

#[cfg(test)]
mod tests {
    use super::Ahead;
    use forge_core::Clock;
    use std::time::{Duration, Instant};

    #[test]
    fn every_scenario_begins_at_noon_utc() {
        let started = Instant::now();
        let clock = Ahead::default();
        let now = clock.now_ms();
        let elapsed = i64::try_from(started.elapsed().as_millis()).unwrap();
        let noon: jiff::Timestamp = "2026-01-01T12:00:00Z".parse().expect("noon UTC");
        let since_noon = now - noon.as_millisecond();
        assert!(
            (0..=elapsed).contains(&since_noon),
            "since noon: {since_noon}"
        );
    }

    #[test]
    fn sleeping_moves_the_clock_ahead() {
        let clock = Ahead::default();
        let started = Instant::now();
        let before = clock.now_ms();
        clock.sleep(Duration::from_secs(5 * 3600));
        let after = clock.now_ms();
        let elapsed = i64::try_from(started.elapsed().as_millis()).unwrap();
        // Subtracting two millisecond readings may round up by one.
        assert!((18_000_000..=18_000_001 + elapsed).contains(&(after - before)));
    }

    #[test]
    fn elapsed_time_still_moves_the_clock_without_a_sleep() {
        let mut clock = Ahead::default();
        let before = clock.now_ms();
        clock.started -= Duration::from_secs(2);
        assert!(clock.now_ms() >= before + 2_000);
    }
}
