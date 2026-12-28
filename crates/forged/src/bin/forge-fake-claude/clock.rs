//! Limit-reset times for the fake, shifted with the scenario's clock when
//! `FORGE_FAKE_CLOCK` names its offset file; otherwise the real clock.

use forge_core::{Clock, SystemClock};
use std::path::Path;

pub fn now_s() -> i64 {
    let path = std::env::var_os("FORGE_FAKE_CLOCK");
    at_ms(SystemClock.now_ms(), path.as_deref().map(Path::new))
        .expect("the fake clock is readable and holds a millisecond offset")
        / 1_000
}

fn at_ms(now: i64, path: Option<&Path>) -> Result<i64, String> {
    let Some(path) = path else {
        return Ok(now);
    };
    let text = std::fs::read_to_string(path).map_err(|e| format!("read fake clock: {e}"))?;
    let offset = text
        .parse::<i64>()
        .map_err(|e| format!("fake clock: {e}"))?;
    now.checked_add(offset)
        .ok_or_else(|| "fake clock overflow".into())
}

#[cfg(test)]
mod tests {
    use super::at_ms;

    #[test]
    fn without_a_scenarios_clock_it_uses_real_time() {
        assert_eq!(at_ms(123_000, None), Ok(123_000));
    }

    #[test]
    fn the_fake_follows_the_scenario_even_as_real_time_passes_two_am() {
        let clock = tempfile::NamedTempFile::new().unwrap();
        let before_two: jiff::Timestamp = "2026-12-27T01:59:59Z".parse().unwrap();
        let noon: jiff::Timestamp = "2026-01-01T12:00:00Z".parse().unwrap();
        let offset = noon.as_millisecond() - before_two.as_millisecond();
        std::fs::write(clock.path(), offset.to_string()).unwrap();
        assert_eq!(
            at_ms(before_two.as_millisecond() + 2_000, Some(clock.path())),
            Ok(noon.as_millisecond() + 2_000)
        );
        // A sleep changes the offset without restarting the session.
        std::fs::write(clock.path(), (offset + 7_200_000).to_string()).unwrap();
        assert_eq!(
            at_ms(before_two.as_millisecond() + 3_000, Some(clock.path())),
            Ok(noon.as_millisecond() + 7_203_000)
        );
    }

    #[test]
    fn a_broken_fake_clock_does_not_fall_back_to_real_time() {
        let clock = tempfile::NamedTempFile::new().unwrap();
        let malformed = at_ms(123_000, Some(clock.path())).unwrap_err();
        assert!(malformed.starts_with("fake clock:"), "{malformed}");
        let missing = at_ms(123_000, Some(&clock.path().join("missing"))).unwrap_err();
        assert!(missing.starts_with("read fake clock:"), "{missing}");
        std::fs::write(clock.path(), i64::MAX.to_string()).unwrap();
        assert_eq!(
            at_ms(123_000, Some(clock.path())).unwrap_err(),
            "fake clock overflow"
        );
    }
}
