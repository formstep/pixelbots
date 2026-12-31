//! What Forge says of a bot's memory (spec §5.3): whose it is, what it was
//! learned from and how it went. The bot's page and `forge memory` say it in
//! the same words.
//!
//! What follows a colon is the bot's, cleaned and on one line; what's before
//! it is Forge's.

use crate::text::{at_place, clean, flowing};
use crate::when::{day, near};
use forge_proto::{MemoryGone, MemoryInfo, MemoryWent, MemoryWhose};

/// The heading over the memories of `whose`: `every project`, a project's
/// name, or `project not known`.
pub fn heading(whose: &MemoryWhose) -> String {
    match whose {
        MemoryWhose::EveryProject => "every project".into(),
        MemoryWhose::Project(project) => clean(project),
        MemoryWhose::NotKnown => "project not known".into(),
    }
}

/// The same in a line of its own: `from shop`, `for every project`.
pub fn whose(whose: &MemoryWhose) -> String {
    let heading = heading(whose);
    match whose {
        MemoryWhose::EveryProject => format!("for {heading}"),
        MemoryWhose::Project(_) => format!("from {heading}"),
        MemoryWhose::NotKnown => heading,
    }
}

/// `learned on #84: each sed stopped you`. One from before reasons were kept
/// has only its card, if it had one.
pub fn learned(memory: &MemoryInfo) -> Option<String> {
    let place = memory.place.as_deref();
    match memory.why.as_deref() {
        Some(why) => Some(because("learned", place, Some(why))),
        None => place
            .filter(|place| crate::text::card_of(place).is_some())
            .map(|card| because("learned", Some(card), None)),
    }
}

/// `replaced on #88: the lockfile is pnpm's now`.
pub fn went(gone: &MemoryGone) -> String {
    let because = |how| because(how, gone.place.as_deref(), gone.why.as_deref());
    match gone.how {
        MemoryWent::Replaced => because("replaced"),
        MemoryWent::Dropped => because("dropped"),
        MemoryWent::MadeRoom => "dropped: made room".into(),
        MemoryWent::Deleted => "deleted by you".into(),
        MemoryWent::EarlierBot => "dropped: an earlier bot's".into(),
    }
}

/// The same in a word, with its day: `replaced · yesterday`.
pub fn went_when(gone: &MemoryGone, now_ms: i64) -> String {
    let how = match gone.how {
        MemoryWent::Replaced => "replaced",
        MemoryWent::Dropped | MemoryWent::MadeRoom | MemoryWent::EarlierBot => "dropped",
        MemoryWent::Deleted => "deleted",
    };
    format!("{how} · {}", day(gone.at_ms, now_ms))
}

/// `now: Use pnpm`: what stands in the place of one that went, if anything
/// does.
pub fn now(gone: &MemoryGone) -> Option<String> {
    let now = gone.now.as_deref()?;
    Some(format!("now: {}", flowing(now)))
}

/// `db, staging · last used yesterday 11:17`.
pub fn tags_and_use(memory: &MemoryInfo, now_ms: i64) -> String {
    let used = match memory.last_used_at_ms {
        Some(at) => format!("last used {}", near(at, now_ms)),
        None => "never used yet".into(),
    };
    if memory.tags.is_empty() {
        used
    } else {
        format!("{} · {used}", clean(&memory.tags.join(", ")))
    }
}

/// What happened, where and why, as far as each is known.
fn because(what: &str, place: Option<&str>, why: Option<&str>) -> String {
    let mut said = what.to_string();
    if let Some(place) = place {
        said = format!("{said} {}", at_place(place));
    }
    if let Some(why) = why {
        said = format!("{said}: {}", flowing(why));
    }
    said
}

#[cfg(test)]
mod tests {
    use super::*;

    fn memory(why: Option<&str>, place: Option<&str>) -> MemoryInfo {
        MemoryInfo {
            id: 1,
            bot: "qa".into(),
            text: "Seed the db first.".into(),
            tags: Vec::new(),
            whose: MemoryWhose::EveryProject,
            why: why.map(String::from),
            place: place.map(String::from),
            tainted: false,
            by_you: false,
            updated_at_ms: 0,
            last_used_at_ms: None,
            score: Some(50),
        }
    }

    #[test]
    fn a_memory_says_what_it_was_learned_from_as_far_as_thats_known() {
        for (why, place, said) in [
            (Some("it failed"), Some("#84"), "learned on #84: it failed"),
            (
                Some("it failed"),
                Some("shop"),
                "learned in shop's chat: it failed",
            ),
            (
                Some("it failed"),
                Some("all"),
                "learned in the factory's chat: it failed",
            ),
            (Some("it failed"), None, "learned: it failed"),
            (None, Some("#84"), "learned on #84"),
        ] {
            assert_eq!(learned(&memory(why, place)).as_deref(), Some(said));
        }
        // Before reasons were kept, and in no card's run.
        for place in [Some("shop"), None] {
            assert_eq!(learned(&memory(None, place)), None);
        }
    }

    #[test]
    fn a_reason_stays_on_its_line_and_moves_no_cursor() {
        let said = learned(&memory(Some("a\u{1b}[2J\nnow: b"), Some("#8")));
        assert_eq!(said.as_deref(), Some("learned on #8: a now: b"));
    }

    #[test]
    fn a_memory_says_how_it_went() {
        let gone = |how, why: Option<&str>| MemoryGone {
            at_ms: 0,
            how,
            why: why.map(String::from),
            place: Some("#88".into()),
            now: None,
        };
        for (how, why, said) in [
            (MemoryWent::Replaced, Some("so"), "replaced on #88: so"),
            (MemoryWent::Replaced, None, "replaced on #88"),
            (MemoryWent::Dropped, Some("so"), "dropped on #88: so"),
            (MemoryWent::MadeRoom, None, "dropped: made room"),
            (MemoryWent::Deleted, None, "deleted by you"),
            (MemoryWent::EarlierBot, None, "dropped: an earlier bot's"),
        ] {
            assert_eq!(went(&gone(how, why)), said);
        }
    }
}
