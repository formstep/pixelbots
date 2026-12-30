//! How often connecting failed by each phone's door, for `forge phone list`
//! (docs/spec-relay.md §5.7, §5.9).
//!
//! It only counts: a door stays open however often that happens, or whoever
//! has a copy of it could lock its phone out. Nor does a phone that came in
//! clear it, as that would hide somebody else's tries. It's kept in memory
//! alone, one number for each of the last hours, so a flood takes no more
//! room than a single try.

use forge_proto::PhoneFailed;
use jiff::Timestamp;
use std::collections::BTreeMap;

/// From how many on it's said. A phone on a bad network fails a few times by
/// itself.
const OFTEN: u32 = 10;
/// How many hours count, the one that's under way among them. So it's never
/// one that's over 24 hours old.
const HOURS: i64 = 24;

/// By the phone's number.
#[derive(Default)]
pub(super) struct Tries(BTreeMap<u32, Failed>);

struct Failed {
    /// How many there were in each hour, by the hours since 1970.
    by_hour: BTreeMap<i64, u32>,
    last: Timestamp,
}

impl Tries {
    /// Another one as phone `number`: how many this hour has with it.
    pub(super) fn failed(&mut self, number: u32, now: Timestamp) -> u32 {
        let its = self.0.entry(number).or_insert_with(|| Failed {
            by_hour: BTreeMap::new(),
            last: now,
        });
        let hour = hour(now);
        its.by_hour.retain(|its, _| counts(*its, hour));
        let times = its.by_hour.entry(hour).or_default();
        *times = times.saturating_add(1);
        its.last = now;
        *times
    }

    /// Phone `number` is gone.
    pub(super) fn forget(&mut self, number: u32) {
        self.0.remove(&number);
    }

    /// The phones by whose door it failed often.
    pub(super) fn often(&self, now: Timestamp) -> impl Iterator<Item = PhoneFailed> {
        let hour = hour(now);
        let phones = self.0.iter().map(move |(number, its)| {
            let recent = its.by_hour.iter().filter(|(its, _)| counts(**its, hour));
            PhoneFailed {
                number: *number,
                times: recent.fold(0, |sum, (_, times)| sum.saturating_add(*times)),
                last_ms: its.last.as_millisecond(),
            }
        });
        phones.filter(|its| its.times >= OFTEN)
    }

    /// How many numbers are kept.
    #[cfg(test)]
    pub(super) fn kept(&self) -> usize {
        self.0.values().map(|its| its.by_hour.len()).sum()
    }

    /// How many are counted, of all phones and however few.
    #[cfg(test)]
    pub(super) fn all(&self) -> u32 {
        self.0.values().flat_map(|its| its.by_hour.values()).sum()
    }
}

/// Whether the one that makes it `times` in its hour is logged: the first
/// ones, and then whenever there are twice as many. So a flood takes a few
/// dozen lines an hour, however big it is.
pub(super) fn is_logged(times: u32) -> bool {
    times <= OFTEN || (times.is_multiple_of(OFTEN) && (times / OFTEN).is_power_of_two())
}

fn hour(at: Timestamp) -> i64 {
    at.as_second().div_euclid(3600)
}

/// Whether what happened in the hour `its` still counts in the hour `now`.
/// One that's to come was written by a clock that has been set back since.
fn counts(its: i64, now: i64) -> bool {
    (0..HOURS).contains(&(now - its))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: i64 = 3600;

    /// `seconds` after an hour began.
    fn at(seconds: i64) -> Timestamp {
        Timestamp::from_second(500_000 * HOUR + seconds).unwrap()
    }

    fn failed(times: u32, now: Timestamp) -> Tries {
        let mut tries = Tries::default();
        for _ in 0..times {
            tries.failed(2, now);
        }
        tries
    }

    fn said(tries: &Tries, now: Timestamp) -> Vec<(u32, u32, i64)> {
        let often = tries.often(now);
        often
            .map(|its| {
                (
                    its.number,
                    its.times,
                    its.last_ms / 1000 - at(0).as_second(),
                )
            })
            .collect()
    }

    #[test]
    fn nine_arent_said_and_ten_are() {
        assert_eq!(said(&failed(9, at(5)), at(6)), []);
        assert_eq!(said(&failed(10, at(5)), at(6)), [(2, 10, 5)]);
    }

    #[test]
    fn each_phone_has_its_own() {
        let mut tries = failed(12, at(5));
        for _ in 0..9 {
            tries.failed(1, at(5));
        }
        assert_eq!(said(&tries, at(5)), [(2, 12, 5)]);
        tries.failed(1, at(7));
        assert_eq!(said(&tries, at(7)), [(1, 10, 7), (2, 12, 5)]);
        tries.forget(2);
        assert_eq!(said(&tries, at(7)), [(1, 10, 7)]);
    }

    /// The hour it happened in, and 23 more.
    #[test]
    fn an_hour_falls_out_after_a_day() {
        let mut tries = failed(3, at(HOUR - 1));
        for _ in 0..9 {
            tries.failed(2, at(HOUR));
        }
        assert_eq!(said(&tries, at(24 * HOUR - 1)), [(2, 12, HOUR)]);
        // The first three are gone, though nothing more failed.
        assert_eq!(said(&tries, at(24 * HOUR)), []);
        tries.failed(2, at(24 * HOUR));
        assert_eq!(said(&tries, at(24 * HOUR)), [(2, 10, 24 * HOUR)]);
        assert_eq!(said(&tries, at(48 * HOUR)), []);
    }

    /// Whoever it is may go on for as long as they like.
    #[test]
    fn a_flood_keeps_one_number_for_each_hour() {
        let mut tries = Tries::default();
        for minute in 0..100 * 60 {
            for _ in 0..30 {
                tries.failed(1, at(minute * 60));
            }
        }
        assert_eq!(tries.kept(), 24);
        let last = 100 * HOUR - 60;
        assert_eq!(said(&tries, at(last)), [(1, 24 * 60 * 30, last)]);
        // And no more hours after the clock was set back.
        tries.failed(1, at(0));
        assert_eq!(tries.kept(), 1);
    }
}
