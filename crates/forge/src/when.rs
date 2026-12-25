//! Days and times in words, on this Mac's clock.
//!
//! The TUI and the CLI say them the same. What's said of a time as seen from
//! now is given the now: only [`now_ms`] reads the clock.

use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{Timestamp, Zoned};

/// The time now, in milliseconds, as forged gives times.
pub fn now_ms() -> i64 {
    Timestamp::now().as_millisecond()
}

/// None for what's no time at all: further off than the calendar goes.
fn here(at_ms: i64) -> Option<Zoned> {
    let at = Timestamp::from_millisecond(at_ms).ok()?;
    Some(at.to_zoned(TimeZone::system()))
}

fn said(at_ms: i64, format: &str) -> String {
    here(at_ms).map_or_else(String::new, |at| {
        at.strftime(format).to_string().to_lowercase()
    })
}

/// A time of day: `14:12`.
pub fn clock(at_ms: i64) -> String {
    said(at_ms, "%H:%M")
}

/// A time of day to the second: `14:12:07`.
pub fn clock_seconds(at_ms: i64) -> String {
    said(at_ms, "%H:%M:%S")
}

/// A time whole, however long ago: `2026-12-16 14:03`.
pub fn date_and_clock(at_ms: i64) -> String {
    said(at_ms, "%Y-%m-%d %H:%M")
}

/// A day of the week that's shown: `wed dec 16`.
pub fn weekday(at_ms: i64) -> String {
    said(at_ms, "%a %b %-d")
}

/// The day a time is on, to tell whether two are on the same one.
pub fn date(at_ms: i64) -> Option<Date> {
    here(at_ms).map(|at| at.date())
}

/// The day a time is on, as a heading: `today`, `yesterday`, or `dec 12`.
pub fn day(at_ms: i64, now_ms: i64) -> String {
    match away(at_ms, now_ms) {
        Some(0) => "today".into(),
        Some(-1) => "yesterday".into(),
        _ => said(at_ms, "%b %-d"),
    }
}

/// A time near now: `11:17` today, `tomorrow 02:00`, `fri 17:45` within a
/// week, else `dec 24 09:00`.
pub fn near(at_ms: i64, now_ms: i64) -> String {
    let day = match away(at_ms, now_ms) {
        Some(0) => return clock(at_ms),
        Some(-1) => "yesterday".into(),
        Some(1) => "tomorrow".into(),
        Some(2..=6) => said(at_ms, "%a"),
        _ => said(at_ms, "%b %-d"),
    };
    format!("{day} {}", clock(at_ms))
}

/// How many days after today a time is, fewer than 0 for those before.
fn away(at_ms: i64, now_ms: i64) -> Option<i32> {
    Some((date(at_ms)? - date(now_ms)?).get_days())
}

/// A length of time in its biggest unit: `40 s`, `4 min`, `3 h`.
pub fn lasted(ms: i64) -> String {
    match ms / 1_000 {
        s @ ..60 => format!("{} s", s.max(0)),
        s @ 60..3_600 => format!("{} min", s / 60),
        s => format!("{} h", s / 3_600),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    /// A time on this Mac's clock.
    fn at(day: Date, hour: i8, minute: i8) -> i64 {
        let at = day.at(hour, minute, 7, 0).to_zoned(TimeZone::system());
        at.expect("a time").timestamp().as_millisecond()
    }

    #[test]
    fn a_time_is_said_as_seen_from_now_whatever_the_hour() {
        for now in [(0, 5), (12, 0), (23, 55)] {
            let now = at(date(2026, 12, 17), now.0, now.1);
            for (on, heading, near_now) in [
                (date(2026, 12, 17), "today", "09:30"),
                (date(2026, 12, 16), "yesterday", "yesterday 09:30"),
                (date(2026, 12, 18), "dec 18", "tomorrow 09:30"),
                (date(2026, 12, 20), "dec 20", "sun 09:30"),
                (date(2026, 12, 24), "dec 24", "dec 24 09:30"),
                (date(2026, 12, 13), "dec 13", "dec 13 09:30"),
                (date(2026, 12, 3), "dec 3", "dec 3 09:30"),
            ] {
                let time = at(on, 9, 30);
                assert_eq!(day(time, now), heading, "{on}");
                assert_eq!(near(time, now), near_now, "{on}");
            }
        }
    }

    #[test]
    fn a_time_is_said_without_a_now_by_its_clock_or_its_date() {
        let time = at(date(2026, 12, 16), 14, 3);
        assert_eq!(clock(time), "14:03");
        assert_eq!(clock_seconds(time), "14:03:07");
        assert_eq!(date_and_clock(time), "2026-12-16 14:03");
        assert_eq!(weekday(time), "wed dec 16");
        assert_eq!(clock(i64::MAX), "", "no time at all");
    }

    #[test]
    fn a_length_of_time_is_said_in_its_biggest_unit() {
        let said = [-5_000, 40_999, 60_000, 3_599_000, 10_800_000].map(lasted);
        assert_eq!(said, ["0 s", "40 s", "1 min", "59 min", "3 h"]);
    }
}
