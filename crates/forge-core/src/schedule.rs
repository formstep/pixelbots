//! When a scheduled routine is due (spec §9.1): a cron line or one time,
//! both wall-clock times where the Mac is, so a sleeping Mac or a change of
//! summer time doesn't drift them.
//!
//! Forge asks what came due since it last looked, not how long to wait: a
//! timer stops while the Mac sleeps, the clock doesn't.

use jiff::civil::{Date, DateTime, Time};
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan, Zoned};
use serde::Serialize;
use std::fmt;
use std::str::FromStr;

/// How far ahead the next time is looked for: 29 February comes back
/// within eight years.
const AHEAD_DAYS: i64 = 8 * 366 + 1;

/// When a routine is due. Serialized as it's shown.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(into = "String")]
pub enum Schedule {
    Cron(Cron),
    /// Once, at this wall-clock time.
    At(DateTime),
}

impl Schedule {
    /// The newest time it was due after `after`, up to and with `until`.
    /// Of several missed (the Mac slept), the one worth catching up.
    pub fn due(&self, after: Timestamp, until: Timestamp, zone: &TimeZone) -> Option<Zoned> {
        let (from, to) = (after.to_zoned(zone.clone()), until.to_zoned(zone.clone()));
        let mut day = to.date();
        while day >= from.date().checked_sub(1.day()).unwrap_or(Date::MIN) {
            let newest = self
                .times(day, zone)
                .filter(|at| at.timestamp() > after && at.timestamp() <= until)
                .max_by_key(Zoned::timestamp);
            if newest.is_some() {
                return newest;
            }
            day = day.yesterday().ok()?;
        }
        None
    }

    /// The first time it's due after `after`; none if it never is again.
    pub fn next(&self, after: Timestamp, zone: &TimeZone) -> Option<Zoned> {
        let mut day = match self {
            Self::At(at) => at.date(),
            Self::Cron(_) => after.to_zoned(zone.clone()).date(),
        };
        for _ in 0..AHEAD_DAYS {
            let first = self
                .times(day, zone)
                .filter(|at| at.timestamp() > after)
                .min_by_key(Zoned::timestamp);
            if first.is_some() || matches!(self, Self::At(_)) {
                return first;
            }
            day = day.tomorrow().ok()?;
        }
        None
    }

    /// When it's due, in words where a few say it, `weekdays at 17:45`; else
    /// the line as written.
    pub fn words(&self) -> String {
        match self {
            Self::Cron(cron) => cron.words().unwrap_or_else(|| cron.line.clone()),
            Self::At(at) => at.to_string(),
        }
    }

    /// When it's due on `day`. A time the clocks skip is due as much later
    /// as they skip; one they repeat is due the first time.
    fn times(&self, day: Date, zone: &TimeZone) -> impl Iterator<Item = Zoned> {
        let times: Vec<Time> = match self {
            Self::At(at) if at.date() == day => vec![at.time()],
            Self::At(_) => Vec::new(),
            Self::Cron(cron) => cron.times(day),
        };
        let zone = zone.clone();
        times
            .into_iter()
            .filter_map(move |time| day.to_datetime(time).to_zoned(zone.clone()).ok())
    }
}

impl fmt::Display for Schedule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Cron(cron) => cron.fmt(f),
            Self::At(at) => at.fmt(f),
        }
    }
}

impl From<Schedule> for String {
    fn from(schedule: Schedule) -> Self {
        schedule.to_string()
    }
}

/// A cron line: minute, hour, day of the month, month, day of the week.
///
/// As cron reads it, a line that names days of the month and days of the
/// week is due on either.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cron {
    /// As written, for showing.
    line: String,
    minutes: Set,
    hours: Set,
    months: Set,
    /// None for `*`.
    days: Option<Set>,
    /// None for `*`; Sunday is 0.
    weekdays: Option<Set>,
}

/// Numbers under 64, one bit each.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Set(u64);

impl Set {
    fn has(self, n: i8) -> bool {
        u32::try_from(n).is_ok_and(|n| n < 64 && self.0 & (1 << n) != 0)
    }

    fn numbers(self) -> impl Iterator<Item = i8> {
        (0..64_i8).filter(move |n| self.has(*n))
    }
}

/// The days of a week as cron counts them, from Sunday.
const WEEK: [&str; 7] = [
    "Sundays",
    "Mondays",
    "Tuesdays",
    "Wednesdays",
    "Thursdays",
    "Fridays",
    "Saturdays",
];

/// A day of [`WEEK`] in three letters, as several are said, so that the
/// time after them has room in a list.
fn short(day: usize) -> Option<&'static str> {
    WEEK.get(day)?.get(..3)
}

impl Cron {
    /// Once a day, on some days of the week or on all: the days and the
    /// time. Nothing for a line that says more.
    fn words(&self) -> Option<String> {
        let one = |set: Set| {
            let mut numbers = set.numbers();
            numbers.next().filter(|_| numbers.next().is_none())
        };
        let (minute, hour) = (one(self.minutes)?, one(self.hours)?);
        let every_month = (1..=12).all(|month| self.months.has(month));
        if !every_month || self.days.is_some() {
            return None;
        }
        // Sunday is 0 too where it's written 7.
        let on = |weekdays: Set| -> Vec<usize> {
            let days = weekdays.numbers().filter_map(|n| usize::try_from(n).ok());
            days.filter(|n| *n < WEEK.len()).collect()
        };
        let days = match self.weekdays.map(on).as_deref() {
            None | Some([0, 1, 2, 3, 4, 5, 6]) => "every day".to_string(),
            Some([1, 2, 3, 4, 5]) => "weekdays".into(),
            Some([first @ .., last]) if first.len() < 3 => {
                let first: Option<Vec<&str>> = first.iter().map(|day| short(*day)).collect();
                match first?.as_slice() {
                    [] => (*WEEK.get(*last)?).to_string(),
                    first => format!("{} and {}", first.join(", "), short(*last)?),
                }
            }
            Some(_) => return None,
        };
        Some(format!("{days} at {hour:02}:{minute:02}"))
    }

    fn times(&self, day: Date) -> Vec<Time> {
        if !self.months.has(day.month()) || !self.on(day) {
            return Vec::new();
        }
        self.hours
            .numbers()
            .flat_map(|h| self.minutes.numbers().map(move |m| (h, m)))
            .filter_map(|(h, m)| Time::new(h, m, 0, 0).ok())
            .collect()
    }

    fn on(&self, day: Date) -> bool {
        let weekday = day.weekday().to_sunday_zero_offset();
        match (self.days, self.weekdays) {
            (None, None) => true,
            (Some(days), None) => days.has(day.day()),
            (None, Some(weekdays)) => weekdays.has(weekday),
            (Some(days), Some(weekdays)) => days.has(day.day()) || weekdays.has(weekday),
        }
    }

    /// Whether any day is ever one of its: 31 February isn't.
    fn comes(&self) -> bool {
        let (Some(days), None) = (self.days, self.weekdays) else {
            return true;
        };
        // A leap year has every day a year can have.
        self.months.numbers().any(|month| {
            days.numbers()
                .any(|day| Date::new(2024, month, day).is_ok())
        })
    }
}

impl fmt::Display for Cron {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.line)
    }
}

/// Why a cron line can't be used.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CronError {
    #[error(
        "a cron line has five fields, minute, hour, day, month and weekday, such as \
         `0 9 * * 1-5`; this has {0}"
    )]
    Fields(usize),
    #[error(
        "`{given}` isn't {field}: use {low} to {high}, `*`, ranges `a-b`, steps `*/n` and lists"
    )]
    Field {
        field: &'static str,
        given: String,
        low: u8,
        high: u8,
    },
    #[error("no month has such a day, so it would never run")]
    Never,
}

/// One field of a cron line: what it's called, what it goes from and to,
/// and the names its numbers have.
struct Field {
    name: &'static str,
    low: u8,
    high: u8,
    names: &'static [&'static str],
}

const MINUTE: Field = Field {
    name: "a minute",
    low: 0,
    high: 59,
    names: &[],
};
const HOUR: Field = Field {
    name: "an hour",
    low: 0,
    high: 23,
    names: &[],
};
const DAY: Field = Field {
    name: "a day of the month",
    low: 1,
    high: 31,
    names: &[],
};
const MONTH: Field = Field {
    name: "a month",
    low: 1,
    high: 12,
    names: &[
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ],
};
/// 7 is Sunday too.
const WEEKDAY: Field = Field {
    name: "a day of the week",
    low: 0,
    high: 7,
    names: &["sun", "mon", "tue", "wed", "thu", "fri", "sat"],
};

impl Field {
    fn read(&self, given: &str) -> Result<Set, CronError> {
        let mut set = 0;
        for part in given.split(',') {
            set |= self.part(part).ok_or_else(|| CronError::Field {
                field: self.name,
                given: given.into(),
                low: self.low,
                high: self.high,
            })?;
        }
        Ok(Set(set))
    }

    fn part(&self, part: &str) -> Option<u64> {
        let (range, step) = match part.split_once('/') {
            Some((range, step)) => (range, Some(digits(step)?)),
            None => (part, None),
        };
        let (from, to) = if range == "*" {
            (self.low, self.high)
        } else if let Some((from, to)) = range.split_once('-') {
            (self.number(from)?, self.number(to)?)
        } else {
            // `5/15` means one thing to some crons and nothing to others.
            let one = self.number(range).filter(|_| step.is_none())?;
            (one, one)
        };
        let step = step.unwrap_or(1);
        if from > to || step == 0 {
            return None;
        }
        Some(
            (from..=to)
                .step_by(step.into())
                .fold(0, |set, n| set | 1 << n),
        )
    }

    fn number(&self, text: &str) -> Option<u8> {
        let named = self
            .names
            .iter()
            .position(|name| name.eq_ignore_ascii_case(text))
            .and_then(|at| u8::try_from(at).ok())
            .map(|at| at + self.low);
        named
            .or_else(|| digits(text))
            .filter(|n| (self.low..=self.high).contains(n))
    }
}

/// Digits only: `parse` takes `+5` too.
fn digits(text: &str) -> Option<u8> {
    text.bytes()
        .all(|b| b.is_ascii_digit())
        .then(|| text.parse().ok())
        .flatten()
}

impl FromStr for Cron {
    type Err = CronError;

    fn from_str(line: &str) -> Result<Self, CronError> {
        let fields: Vec<&str> = line.split_whitespace().collect();
        let [minute, hour, day, month, weekday] = fields[..] else {
            return Err(CronError::Fields(fields.len()));
        };
        let unless_any = |field: &Field, given: &str| match given {
            "*" => Ok(None),
            given => field.read(given).map(Some),
        };
        let cron = Self {
            line: fields.join(" "),
            minutes: MINUTE.read(minute)?,
            hours: HOUR.read(hour)?,
            months: MONTH.read(month)?,
            days: unless_any(&DAY, day)?,
            weekdays: unless_any(&WEEKDAY, weekday)?.map(|Set(days)| Set(days | (days >> 7) & 1)),
        };
        if cron.comes() {
            Ok(cron)
        } else {
            Err(CronError::Never)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Norway: summer time from the last Sunday of March to October's.
    fn oslo() -> TimeZone {
        TimeZone::posix("CET-1CEST,M3.5.0,M10.5.0/3").expect("a zone")
    }

    fn at(text: &str) -> Timestamp {
        let civil: DateTime = text.parse().expect("a time");
        civil.to_zoned(oslo()).expect("in Oslo").timestamp()
    }

    fn cron(line: &str) -> Schedule {
        Schedule::Cron(line.parse().expect(line))
    }

    fn shown(found: Option<Zoned>) -> String {
        found.map_or("never".into(), |at| at.strftime("%a %F %H:%M").to_string())
    }

    #[test]
    fn a_line_is_next_due_when_cron_would_run_it() {
        // 2026-12-17 is a Thursday.
        for (line, after, next) in [
            ("0 9 * * *", "2026-12-17T08:59:59", "Thu 2026-12-17 09:00"),
            ("0 9 * * *", "2026-12-17T09:00", "Fri 2026-12-18 09:00"),
            ("*/15 * * * *", "2026-12-17T09:01", "Thu 2026-12-17 09:15"),
            (
                "5-20/5,50 8 * * *",
                "2026-12-17T08:20",
                "Thu 2026-12-17 08:50",
            ),
            ("0 9 * * 1-5", "2026-12-18T09:00", "Mon 2026-12-21 09:00"),
            (
                "0 9 * * mon-FRI",
                "2026-12-18T09:00",
                "Mon 2026-12-21 09:00",
            ),
            ("0 9 * * 7", "2026-12-17T09:00", "Sun 2026-12-20 09:00"),
            ("0 9 * * 0", "2026-12-17T09:00", "Sun 2026-12-20 09:00"),
            ("0 0 1 jan *", "2026-12-17T09:00", "Fri 2027-01-01 00:00"),
            ("0 0 29 2 *", "2026-12-17T09:00", "Tue 2028-02-29 00:00"),
            // Either: the 24th, or a Monday.
            ("0 9 24 * 1", "2026-12-17T09:00", "Mon 2026-12-21 09:00"),
            ("0 9 24 * 1", "2026-12-21T09:00", "Thu 2026-12-24 09:00"),
        ] {
            assert_eq!(
                shown(cron(line).next(at(after), &oslo())),
                next,
                "{line} after {after}"
            );
        }
    }

    #[test]
    fn a_line_a_few_words_say_is_said_in_words() {
        for (line, words) in [
            ("20 9 * * *", "every day at 09:20"),
            ("20 9 * * 0-6", "every day at 09:20"),
            ("45 17 * * 1-5", "weekdays at 17:45"),
            ("20 9 * * 3", "Wednesdays at 09:20"),
            ("0 0 * * 7", "Sundays at 00:00"),
            ("0 8 * * 1,4", "Mon and Thu at 08:00"),
            ("0 8 * * 1,3,5", "Mon, Wed and Fri at 08:00"),
        ] {
            assert_eq!(cron(line).words(), words, "{line}");
        }
        // What the words would leave out keeps the line.
        for line in [
            "*/15 * * * *",
            "0 9,17 * * *",
            "0 9 1 * *",
            "0 9 * 1-6 *",
            "0 9 1 * 1",
            "0 9 * * 0,1,2,3",
        ] {
            assert_eq!(cron(line).words(), line);
        }
    }

    #[test]
    fn of_several_missed_the_newest_is_due() {
        let daily = cron("0 9 * * *");
        let due = |after, until| shown(daily.due(at(after), at(until), &oslo()));
        assert_eq!(
            due("2026-12-14T10:00", "2026-12-17T08:00"),
            "Wed 2026-12-16 09:00"
        );
        assert_eq!(
            due("2026-12-14T10:00", "2026-12-17T09:00"),
            "Thu 2026-12-17 09:00"
        );
        assert_eq!(due("2026-12-17T09:00", "2026-12-18T08:59"), "never");
        assert_eq!(due("2026-12-17T08:59", "2026-12-17T08:59:59"), "never");
    }

    #[test]
    fn one_time_comes_once() {
        let once = Schedule::At("2026-12-24T15:00".parse().expect("a time"));
        assert_eq!(
            shown(once.next(at("2026-12-17T09:00"), &oslo())),
            "Thu 2026-12-24 15:00"
        );
        assert_eq!(shown(once.next(at("2026-12-24T15:00"), &oslo())), "never");
        let due = |after, until| shown(once.due(at(after), at(until), &oslo()));
        assert_eq!(
            due("2026-12-17T09:00", "2027-01-02T09:00"),
            "Thu 2026-12-24 15:00"
        );
        assert_eq!(due("2026-12-24T15:00", "2027-01-02T09:00"), "never");
    }

    /// The clocks go from 02:00 to 03:00 on 2026-03-29, and from 03:00 back
    /// to 02:00 on 2026-10-25.
    #[test]
    fn a_wall_clock_time_comes_once_when_the_clocks_change() {
        let daily = cron("30 2 * * *");
        assert_eq!(
            shown(daily.next(at("2026-03-28T12:00"), &oslo())),
            "Sun 2026-03-29 03:30",
            "as much later as the clocks skipped"
        );
        let first = daily.next(at("2026-10-24T12:00"), &oslo()).expect("due");
        assert_eq!(
            first.strftime("%F %H:%M %z").to_string(),
            "2026-10-25 02:30 +0200"
        );
        let after = daily.next(first.timestamp(), &oslo());
        assert_eq!(
            shown(after),
            "Mon 2026-10-26 02:30",
            "not again an hour later"
        );
    }

    /// The same change of the clocks, for a time missed across it.
    #[test]
    fn a_time_missed_as_the_clocks_changed_is_due_once() {
        let daily = cron("30 2 * * *");
        let due = |after, until| shown(daily.due(after, until, &oslo()));
        // Skipped: it comes as much later, and not before.
        let before = at("2026-03-29T01:00");
        assert_eq!(due(before, at("2026-03-29T03:29")), "never");
        assert_eq!(due(before, at("2026-03-29T03:30")), "Sun 2026-03-29 03:30");
        // Repeated: the first 02:30 is it, the second an hour later isn't.
        let first = at("2026-10-25T02:30");
        let second = first + 1.hour();
        assert_eq!(due(at("2026-10-25T01:00"), first), "Sun 2026-10-25 02:30");
        assert_eq!(due(first, second + 10.minutes()), "never");
        assert_eq!(
            due(at("2026-10-25T01:00"), second + 10.minutes()),
            "Sun 2026-10-25 02:30"
        );
    }

    /// A month that lacks the day is passed over, a year too.
    #[test]
    fn a_day_a_month_lacks_waits_for_a_month_that_has_it() {
        for (line, after, next) in [
            ("0 9 31 * *", "2027-01-31T09:00", "Wed 2027-03-31 09:00"),
            ("0 9 30 * *", "2027-01-30T09:00", "Tue 2027-03-30 09:00"),
            ("0 9 29 * *", "2027-01-29T09:00", "Mon 2027-03-29 09:00"),
            ("0 9 29 * *", "2028-01-29T09:00", "Tue 2028-02-29 09:00"),
            ("0 9 31 3,4 *", "2027-03-31T09:00", "Fri 2028-03-31 09:00"),
            ("59 23 31 12 *", "2026-12-31T23:59", "Fri 2027-12-31 23:59"),
            ("0 0 1 * *", "2026-12-31T23:59:59", "Fri 2027-01-01 00:00"),
        ] {
            assert_eq!(
                shown(cron(line).next(at(after), &oslo())),
                next,
                "{line} after {after}"
            );
        }
        // Missed over the short months: the newest day there was.
        let monthly = cron("0 9 31 * *");
        assert_eq!(
            shown(monthly.due(at("2027-01-31T09:00"), at("2027-05-30T12:00"), &oslo())),
            "Wed 2027-03-31 09:00"
        );
    }

    #[test]
    fn a_line_cron_wouldnt_read_is_refused_with_why() {
        for (line, why) in [
            ("", "this has 0"),
            ("0 9 * *", "this has 4"),
            ("0 0 9 * * *", "this has 6"),
            ("@daily", "this has 1"),
            ("60 9 * * *", "`60` isn't a minute: use 0 to 59"),
            ("0 24 * * *", "`24` isn't an hour"),
            ("0 9 0 * *", "isn't a day of the month: use 1 to 31"),
            ("0 9 * 13 *", "isn't a month"),
            ("0 9 * * 8", "isn't a day of the week"),
            ("0 9 * * 5-1", "`5-1`"),
            ("*/0 9 * * *", "`*/0`"),
            ("5/15 9 * * *", "`5/15`"),
            ("+5 9 * * *", "`+5`"),
            ("1,, 9 * * *", "`1,,`"),
            ("- 9 * * *", "`-`"),
            ("0 9 31 2 *", "never run"),
            ("0 9 30-31 feb *", "never run"),
        ] {
            let refused = line.parse::<Cron>().expect_err(line).to_string();
            assert!(refused.contains(why), "{line}: {refused}");
        }
        "0 9 29 2 *".parse::<Cron>().expect("in leap years");
        "0 9 31 2 1"
            .parse::<Cron>()
            .expect("on Mondays in February");
    }
}
