//! What a memory's score is and how it moves (ADR 67, point 14), in
//! hundredths. The numbers are a first guess, and stand here alone; when
//! each applies is `forge_store::memories::score`'s to say.

/// Under this a memory is dropped.
pub const LOWEST: i64 = 30;
/// No memory has more.
pub const HIGHEST: i64 = 90;

/// What one starts at that its bot learned by itself.
const LEARNED: i64 = 50;
/// What one starts at that you told its bot.
const TOLD: i64 = 70;
/// What one starts at that's marked, whoever told it.
const MARKED: i64 = 40;

/// What one gains when it held.
const HELD: i64 = 10;
/// What one loses when it was wrong.
const WRONG: i64 = 20;
/// What one loses in a week of its bot's work that had no use for it.
pub const IDLE_WEEK: i64 = 2;

/// The average at which two that say the same are for every project.
const GENERAL: i64 = 80;

/// How long a week is.
pub const WEEK_MS: i64 = 7 * 24 * 60 * 60 * 1000;

/// Where what a run saves comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// Its bot found it out.
    Learned,
    /// You told its bot: your own typed message started the run, which has
    /// read nothing from outside.
    You,
}

/// What a memory starts at.
pub fn start(source: Source, marked: bool) -> i64 {
    match source {
        _ if marked => MARKED,
        Source::Learned => LEARNED,
        Source::You => TOLD,
    }
}

/// The score of one that was at `score` and held.
pub fn held(score: i64) -> i64 {
    (score + HELD).min(HIGHEST)
}

/// The score of one that was at `score` and was wrong.
pub fn wrong(score: i64) -> i64 {
    score - WRONG
}

/// What the one memory is at that two become which say the same, if their
/// scores are enough for it to be for every project.
pub fn of_both(one: i64, other: i64) -> Option<i64> {
    let both = i64::midpoint(one, other);
    (one + other >= 2 * GENERAL).then_some(both)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_marked_one_starts_lowest_whoever_told_it() {
        assert_eq!(start(Source::Learned, false), 50);
        assert_eq!(start(Source::You, false), 70);
        assert_eq!(start(Source::Learned, true), 40);
        assert_eq!(start(Source::You, true), 40);
    }

    #[test]
    fn a_score_stops_at_the_highest() {
        assert_eq!(held(50), 60);
        assert_eq!(held(85), 90);
        assert_eq!(held(90), 90);
        assert_eq!(wrong(50), 30);
    }

    #[test]
    fn two_are_general_at_an_average_of_80() {
        assert_eq!(of_both(90, 70), Some(80));
        assert_eq!(of_both(90, 69), None);
        assert_eq!(of_both(88, 90), Some(89));
    }
}
