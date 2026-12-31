//! What comes of a roll call (spec §6.2): what each of its runs has to say,
//! if anything, and the one line Forge posts when nobody said a thing or
//! some couldn't answer.
//!
//! Which run ends the roll call is read from the store, in the transaction
//! that ends it. The store takes one of those at a time, so of two that end
//! at once the second finds the first ended, and the line comes once.

use crate::host::post_notice;
use forge_core::caller::Caller;
use forge_core::ids::IdGen;
use forge_core::run::{RunMode, RunStatus};
use forge_core::text::listed;
use forge_store::runs::Run;
use forge_store::{StoreError, Tx, messages, runs};
use std::borrow::Cow;

/// What a bot answers when it has nothing to say. It's never posted.
pub const SILENT: &str = "[nothing to add]";

/// What a roll call posts of its last reply `text`, without the
/// [`SILENT`] mark; `None` when the bot stays silent.
pub fn reply(text: &str) -> Option<String> {
    let mut left = Cow::Borrowed(text);
    while let Some(without) = without_a_mark(&left) {
        left = Cow::Owned(without);
    }
    let left = left.trim();
    let marked = left != text.trim();
    // What's left around a mark may be a full stop or half a pair of stars.
    let says = if marked {
        left.contains(char::is_alphanumeric)
    } else {
        !left.is_empty()
    };
    says.then(|| left.to_string())
}

/// `text` without its first [`SILENT`] mark, nor the full stop after it or
/// the pairs of stars, quotes and the like around it; `None` if it has no
/// mark.
fn without_a_mark(text: &str) -> Option<String> {
    let (at, end) = text.match_indices('[').find_map(|(at, _)| {
        let inside = &text[at + 1..];
        let end = inside.find(']')?;
        is_mark(&inside[..end]).then_some((at, at + 1 + end + 1))
    })?;
    let (before, after) = without_pairs(&text[..at], &text[end..]);
    let after = after.strip_prefix('.').unwrap_or(after);
    let (before, after) = without_pairs(before, after);
    let before = before.trim_end_matches(' ');
    let apart = !before.is_empty() && after.starts_with(|c: char| !c.is_whitespace());
    let between = if apart { " " } else { "" };
    Some(format!("{before}{between}{after}"))
}

/// Whether `inside` is what stands between the brackets of [`SILENT`], in
/// any case and however spaced.
fn is_mark(inside: &str) -> bool {
    let words = inside.trim().trim_end_matches('.').split_whitespace();
    let mark = SILENT.trim_matches(['[', ']']).split(' ');
    words.map(str::to_lowercase).eq(mark)
}

/// `before` and `after` without the marks of emphasis, code or quotation
/// that `before` ends with and `after` starts with.
fn without_pairs<'t>(mut before: &'t str, mut after: &'t str) -> (&'t str, &'t str) {
    while let Some(mark) = after.chars().next().filter(|c| "*_`~\"'".contains(*c)) {
        let (Some(b), Some(a)) = (before.strip_suffix(mark), after.strip_prefix(mark)) else {
            break;
        };
        (before, after) = (b, a);
    }
    (before, after)
}

/// End the run `id` as `to`. If that ends its roll call, what came of it is
/// said first: whoever waits for the runs has read it when the last ends.
pub fn end(
    tx: &mut Tx<'_>,
    ids: &dyn IdGen,
    id: &str,
    to: RunStatus,
    error: Option<&str>,
) -> Result<Run, StoreError> {
    before(tx, ids, id, to)?;
    runs::set_status(tx, id, to, None, error)
}

/// [`end`] the run `id`, which you cancelled where `by` says.
pub fn cancel(tx: &mut Tx<'_>, ids: &dyn IdGen, id: &str, by: Caller) -> Result<Run, StoreError> {
    before(tx, ids, id, RunStatus::Cancelled)?;
    runs::cancel(tx, id, by)
}

/// Say what came of the roll call that ends as its run `id` becomes `to`.
fn before(tx: &mut Tx<'_>, ids: &dyn IdGen, id: &str, to: RunStatus) -> Result<(), StoreError> {
    let run = runs::get(tx.conn(), id)?;
    if let Some((run, message)) = run.as_ref().and_then(of_roll_call) {
        let mut all = runs::roll_call(tx.conn(), message)?;
        for one in all.iter_mut().filter(|one| one.id == run.id) {
            one.status = to;
        }
        close(tx, ids, &all)?;
    }
    Ok(())
}

/// Say what came of the roll calls that ended with `recovered`, the runs a
/// crash cut off.
pub fn recovered(tx: &mut Tx<'_>, ids: &dyn IdGen, recovered: &[Run]) -> Result<(), StoreError> {
    let mut seen = Vec::new();
    for (_, message) in recovered.iter().filter_map(of_roll_call) {
        if !seen.contains(&message) {
            seen.push(message);
            let all = runs::roll_call(tx.conn(), message)?;
            close(tx, ids, &all)?;
        }
    }
    Ok(())
}

/// `run` and the message that called the roll, if it's of a roll call.
fn of_roll_call(run: &Run) -> Option<(&Run, &str)> {
    let message = run.trigger_message.as_deref()?;
    (run.mode == RunMode::RollCall).then_some((run, message))
}

/// Post what came of a roll call, all of whose runs are `all`, if they've
/// all ended and there's something to say of it.
fn close(tx: &mut Tx<'_>, ids: &dyn IdGen, all: &[Run]) -> Result<(), StoreError> {
    let Some(first) = all.first() else {
        return Ok(());
    };
    if all.iter().any(|run| !run.status.is_terminal()) {
        return Ok(());
    }
    // One you stopped had no chance to say whether it had something to add.
    let mut quiet = all.iter().all(|run| run.status != RunStatus::Cancelled);
    for run in all {
        quiet &= messages::last_said(tx.conn(), &run.id)?.is_none();
    }
    let failed: Vec<&Run> = all
        .iter()
        .filter(|run| run.status == RunStatus::Failed)
        .collect();
    let Some(text) = came_of_it(&failed, all.len(), quiet) else {
        return Ok(());
    };
    let look_at = failed.first().map(|run| run.id.as_str());
    let id = ids.new_uuid().to_string();
    post_notice(tx, &id, &first.channel, &text, look_at)
}

/// The line about a roll call of `runs` runs that ended, if it needs one:
/// `failed` are those that couldn't answer, and `quiet` says that the rest
/// had nothing to add.
fn came_of_it(failed: &[&Run], runs: usize, quiet: bool) -> Option<String> {
    let Some(first) = failed.first() else {
        return quiet.then(|| "Nobody had anything to add.".to_string());
    };
    let bots: Vec<String> = failed.iter().map(|run| run.bot.clone()).collect();
    let names = listed(&bots);
    let others = if quiet && failed.len() < runs {
        " Nobody else had anything to add."
    } else {
        ""
    };
    Some(format!(
        "{names} couldn't answer: run #{} says why.{others}",
        first.number
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mark_is_silence_however_its_written() {
        for silent in [
            "[nothing to add]",
            "  [nothing to add]\n",
            "[nothing to add].",
            "**[nothing to add]**",
            "**[nothing to add].**",
            "_[Nothing to add]_",
            "`[nothing to add]`",
            "\"[NOTHING TO ADD]\"",
            "[ nothing  to\nadd ]",
            "[nothing to add.]",
            "**[nothing to add]",
            "- [nothing to add]",
            "[nothing to add]\n\n[nothing to add]",
            "",
            " \n ",
        ] {
            assert_eq!(reply(silent), None, "{silent:?}");
        }
    }

    #[test]
    fn a_reply_with_words_besides_the_mark_is_posted_without_it() {
        for (written, posted) in [
            ("The export is on main.", "The export is on main."),
            ("The test fails. [nothing to add]", "The test fails."),
            (
                "[nothing to add] But the test fails.",
                "But the test fails.",
            ),
            (
                "The test fails.\n\n**[nothing to add]**.",
                "The test fails.",
            ),
            ("It fails [nothing to add] on main.", "It fails on main."),
            ("It fails.[nothing to add]Look.", "It fails. Look."),
            // Not the mark: words and links as anyone writes them.
            ("nothing to add", "nothing to add"),
            ("[nothing] to add", "[nothing] to add"),
            ("[nothing to add", "[nothing to add"),
            ("See [the run] é[", "See [the run] é["),
            ("👍", "👍"),
        ] {
            assert_eq!(reply(written).as_deref(), Some(posted), "{written:?}");
        }
    }
}
