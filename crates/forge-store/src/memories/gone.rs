//! Memories that are gone (ADR 67): replaced, dropped, let go to make room
//! or for want of use, an earlier bot's, or deleted by you when you still
//! could.
//!
//! No search or run has one. For [`GONE_KEPT_MS`] you see it on its bot's
//! page ([`lately`]), and its bot can read it by its number. Then its text
//! goes for good; the row stays, so that no number is given out twice.

use super::{COLUMNS, FROM, LEAST_WORTH, Memory, Refused, event_data, may_touch, query, subject};
use crate::{Result, Tx, runs};
use forge_core::memory::GONE_KEPT_MS;
use rusqlite::{Connection, params};
use serde_json::json;

/// How a memory went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum How {
    /// Another took its place.
    Replaced,
    /// Its bot dropped it, or said once too often that it was wrong.
    Dropped,
    /// It had the lowest score when its bot saved one too many.
    MadeRoom,
    /// You deleted it, before a bot alone kept its memories up.
    Deleted,
    /// Forge made a new bot with the id of the one that kept it.
    EarlierBot,
    /// It wasn't needed for so many weeks that its score ran out.
    Faded,
}

impl How {
    const ALL: [Self; 6] = [
        Self::Replaced,
        Self::Dropped,
        Self::MadeRoom,
        Self::Deleted,
        Self::EarlierBot,
        Self::Faded,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Replaced => "replaced",
            Self::Dropped => "dropped",
            Self::MadeRoom => "made_room",
            Self::Deleted => "deleted",
            Self::EarlierBot => "earlier_bot",
            Self::Faded => "faded",
        }
    }

    pub(super) fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|how| how.as_str() == name)
    }
}

/// When, how and why a memory went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gone {
    pub at_ms: i64,
    pub how: How,
    /// Why its bot dropped it, or that it became one with another. Why one
    /// was replaced otherwise, the other says ([`Went::why`]).
    pub why: Option<String>,
    /// The number of the run it went in, and that one's card.
    pub run: Option<i64>,
    pub card: Option<i64>,
    /// The chat that run was in, as its place is named.
    pub chat: Option<String>,
    /// The one that took its place.
    pub replaced_by: Option<i64>,
}

/// What a memory goes for.
#[derive(Debug, Clone, Copy)]
pub(super) struct Going<'a> {
    pub how: How,
    /// The id of the run it goes in, if it's one that lets it go.
    pub run: Option<&'a str>,
    pub why: Option<&'a str>,
}

/// A memory that went, and what those after it say of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Went {
    pub memory: Memory,
    pub gone: Gone,
    /// Why its bot dropped it, or saved the one that took its place.
    pub why: Option<String>,
    /// The text that stands in its place now, however many times it was
    /// replaced since; `None` if none does.
    pub now: Option<String>,
}

/// `bot`'s memories that went less than [`GONE_KEPT_MS`] before `now_ms`, the
/// last gone first.
pub fn lately(conn: &Connection, bot: &str, now_ms: i64) -> Result<Vec<Went>> {
    let all = query(
        conn,
        &format!(
            "SELECT {COLUMNS} FROM {FROM}
             WHERE m.bot_id = ?1 AND m.deleted_at > ?2 AND m.body != ''
             ORDER BY m.deleted_at DESC, m.id DESC"
        ),
        params![bot, now_ms - GONE_KEPT_MS],
    )?;
    all.into_iter().map(|memory| went(conn, memory)).collect()
}

/// `memory`, which is gone, with what those after it say of it.
fn went(conn: &Connection, memory: Memory) -> Result<Went> {
    let gone = memory.gone.clone().expect("only one that's gone is asked");
    let mut next = replaced_by(conn, &memory)?;
    let its_reason = next.as_ref().and_then(|by| by.why.clone());
    // Each still stood when the one before it went, so this ends.
    while let Some(by) = next.take_if(|by| by.gone.is_some()) {
        next = replaced_by(conn, &by)?;
    }
    Ok(Went {
        why: gone.why.clone().or(its_reason),
        now: next.map(|standing| standing.body),
        memory,
        gone,
    })
}

/// The one that took the place of `memory`, if one did, gone or not.
fn replaced_by(conn: &Connection, memory: &Memory) -> Result<Option<Memory>> {
    match memory.gone.as_ref().and_then(|gone| gone.replaced_by) {
        Some(by) => super::of_bot(conn, &memory.bot, by),
        None => Ok(None),
    }
}

/// Drop `bot`'s memory `id` in the run `run_id`, for `why`; announced as
/// `memory.deleted`. A marked run drops only a marked one.
///
/// Whether you told the run to drop what isn't its project's is checked
/// before it comes here.
pub fn drop_one(
    tx: &mut Tx<'_>,
    bot: &str,
    id: i64,
    run_id: &str,
    why: &str,
) -> Result<Result<Memory, Refused>> {
    let Some(memory) = super::current(tx.conn(), bot, id)? else {
        return Ok(Err(Refused::Missing));
    };
    if !may_touch(runs::tainted(tx.conn(), run_id)?, &memory) {
        return Ok(Err(Refused::Unmarked));
    }
    let dropped = Going {
        how: How::Dropped,
        run: Some(run_id),
        why: Some(why),
    };
    go(tx, &memory, dropped)?;
    Ok(Ok(memory))
}

/// Let the one of `bot`'s memories with the lowest score go for a new one,
/// and the least used of those with the same. The new one is
/// `marked` or not: a marked one takes no unmarked one's place. The one it's
/// the `same_as` stays, as both stand. Whether one went.
pub(super) fn make_room(
    tx: &mut Tx<'_>,
    bot: &str,
    marked: bool,
    same_as: Option<i64>,
    run: &str,
) -> Result<bool> {
    let least = query(
        tx.conn(),
        &format!(
            "SELECT {COLUMNS} FROM {FROM}
             WHERE m.bot_id = ?1 AND m.deleted_at IS NULL AND (m.tainted = 1 OR ?2 = 0)
                 AND m.id IS NOT ?3
             ORDER BY {LEAST_WORTH} LIMIT 1"
        ),
        params![bot, marked, same_as],
    )?;
    let Some(least) = least.first() else {
        return Ok(false);
    };
    let made_room = Going {
        how: How::MadeRoom,
        run: Some(run),
        why: None,
    };
    go(tx, least, made_room)?;
    Ok(true)
}

/// Let all go that an earlier bot called `bot` kept, as Forge makes a new one.
///
/// Memories are kept by a bot's id and outlive it, and nothing tells you that
/// the new one would start with them. For the write that makes the new one
/// yours, or one before its files are there.
pub fn earlier_bots(tx: &mut Tx<'_>, bot: &str) -> Result<()> {
    let kept = query(
        tx.conn(),
        &format!("SELECT {COLUMNS} FROM {FROM} WHERE m.bot_id = ?1 AND m.deleted_at IS NULL"),
        [bot],
    )?;
    for memory in &kept {
        let going = Going {
            how: How::EarlierBot,
            run: None,
            why: None,
        };
        go(tx, memory, going)?;
    }
    Ok(())
}

/// `memory` goes; announced as `memory.deleted`, with how and in which run.
pub(super) fn go(tx: &mut Tx<'_>, memory: &Memory, going: Going<'_>) -> Result<()> {
    let Going { how, run, why } = going;
    tx.conn().execute(
        "UPDATE memories SET deleted_at = ?2, gone = ?3, gone_run_id = ?4, gone_why = ?5
         WHERE id = ?1",
        params![memory.id, tx.now_ms(), how.as_str(), run, why],
    )?;
    let number = match run {
        Some(run) => runs::get(tx.conn(), run)?.map(|run| run.number),
        None => None,
    };
    let mut data = event_data(memory);
    data["gone"] = json!(how.as_str());
    data["gone_run"] = json!(number);
    tx.event("memory.deleted", &subject(memory.id), data)?;
    Ok(())
}

/// Delete the words of the memories that went [`GONE_KEPT_MS`] ago or longer.
/// How many there were.
pub fn purge(tx: &mut Tx<'_>) -> Result<usize> {
    Ok(tx.conn().execute(
        "UPDATE memories SET body = '', tags = '', why = NULL, gone_why = NULL
         WHERE deleted_at <= ?1 AND body != ''",
        [tx.now_ms() - GONE_KEPT_MS],
    )?)
}

/// Erase the memories `which` says, `?2` in it being `of`, for something you
/// delete: they're as those that went [`GONE_KEPT_MS`] ago, a number, and
/// whose bot's it was. The search index is made anew: an entry that's deleted
/// leaves its words there until it's merged.
pub(crate) fn erase(tx: &mut Tx<'_>, which: &str, of: &str) -> Result<()> {
    tx.conn().execute(
        &format!(
            "UPDATE memories SET body = '', tags = '', why = NULL, gone_why = NULL, project = NULL,
                 deleted_at = COALESCE(deleted_at, ?1), gone = COALESCE(gone, 'deleted')
             WHERE {which}"
        ),
        params![tx.now_ms(), of],
    )?;
    let rebuild = "INSERT INTO memories_fts(memories_fts) VALUES ('rebuild')";
    tx.conn().execute(rebuild, [])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memories::tests::{by_bot, change, learned};
    use crate::memories::{Beside, NewMemory, list, matching, of_bot, save};
    use crate::testing::{insert_run, store};

    /// A clean run `r` and the marked run `m`.
    fn two_runs(tx: &mut Tx<'_>) -> Result<()> {
        insert_run(tx, "r")?;
        insert_run(tx, "m")?;
        runs::taint(tx, "m", "a page")
    }

    #[tokio::test]
    async fn a_dropped_one_says_why_and_is_read_for_30_days_by_its_number_alone() {
        let (_dir, store) = store().await;
        let ((), events) = store
            .write(10, |tx| {
                two_runs(tx)?;
                let id = learned(tx, "web", "The tests need Postgres.")?;
                drop_one(tx, "qa", id, "r", "you said so")?.expect("dropped");
                let again = drop_one(tx, "qa", id, "r", "twice")?;
                assert_eq!(again, Err(Refused::Missing));
                assert_eq!(matching::search(tx.conn(), "qa", "postgres", None, 9)?, []);
                let read = of_bot(tx.conn(), "qa", id)?.expect("still read");
                assert_eq!(read.body, "The tests need Postgres.");
                let gone = Gone {
                    at_ms: 10,
                    how: How::Dropped,
                    why: Some("you said so".into()),
                    run: Some(1),
                    card: None,
                    chat: Some("all".into()),
                    replaced_by: None,
                };
                assert_eq!(read.gone, Some(gone));
                assert_eq!(of_bot(tx.conn(), "developer", id)?, None, "its bot's alone");
                Ok(())
            })
            .await
            .unwrap();
        let last = events.last().expect("an event");
        assert_eq!(last.kind, "memory.deleted");
        assert_eq!(
            (&last.data["gone"], &last.data["gone_run"]),
            (&json!("dropped"), &json!(1))
        );
    }

    #[tokio::test]
    async fn after_30_days_the_words_go_for_good_and_the_number_isnt_used_again() {
        let (_dir, store) = store().await;
        let kept = store.write(10, |tx| {
            insert_run(tx, "r")?;
            learned(tx, "shop", "Stays.")?;
            for body in ["The first zebra.", "The other zebra."] {
                let dropped = learned(tx, "shop", body)?;
                drop_one(tx, "qa", dropped, "r", "a zebra")?.expect("dropped");
            }
            Ok(())
        });
        kept.await.unwrap();
        let day_29 = store.write(9 + GONE_KEPT_MS, purge).await.unwrap().0;
        assert_eq!(day_29, 0);
        let read = store.read(|c| {
            let gone = lately(c, "qa", 9 + GONE_KEPT_MS)?;
            let ids: Vec<i64> = gone.iter().map(|went| went.memory.id).collect();
            Ok((
                of_bot(c, "qa", 3)?.is_some(),
                ids,
                lately(c, "qa", 10 + GONE_KEPT_MS)?.len(),
                lately(c, "developer", 10)?.len(),
            ))
        });
        assert_eq!(read.await.unwrap(), (true, vec![3, 2], 0, 0));

        let day_30 = store.write(10 + GONE_KEPT_MS, |tx| {
            let went = purge(tx)?;
            Ok((went, purge(tx)?, learned(tx, "shop", "New.")?))
        });
        assert_eq!(day_30.await.unwrap().0, (2, 0, 4));
        let left = store.read(|c| {
            let words: String = c.query_row(
                "SELECT group_concat(body || tags || COALESCE(why, '') || COALESCE(gone_why, ''))
                 FROM memories",
                [],
                |r| r.get(0),
            )?;
            let found: i64 = c.query_row(
                "SELECT COUNT(*) FROM memories_fts WHERE memories_fts MATCH 'zebra'",
                [],
                |r| r.get(0),
            )?;
            Ok((words, found, of_bot(c, "qa", 2)?, of_bot(c, "qa", 3)?))
        });
        let words = "Stays.it was so,,,New.it was so".to_string();
        assert_eq!(left.await.unwrap(), (words, 0, None, None));
    }

    #[tokio::test]
    async fn one_that_went_says_why_and_what_stands_there_now_unless_thats_gone_too() {
        let (_dir, store) = store().await;
        let tried = store.write(10, |tx| {
            insert_run(tx, "r")?;
            let first = learned(tx, "shop", "Use npm.")?;
            let instead_of = |id, body, why| NewMemory {
                beside: Some(Beside::Replaces(id)),
                why,
                ..by_bot("qa", body, &[])
            };
            // Each that went, the last first: its text, why, and what's there.
            let all = |tx: &Tx<'_>| {
                let went = lately(tx.conn(), "qa", 10)?.into_iter();
                let said = went.map(|w| (w.memory.body, w.why.unwrap_or_default(), w.now));
                Ok::<_, crate::StoreError>(said.collect::<Vec<_>>())
            };
            let one = |body: &str, why: &str, now: Option<&str>| {
                (body.to_string(), why.to_string(), now.map(String::from))
            };
            let yarn = instead_of(first, "Use yarn.", "npm was slow");
            let second = save(tx, yarn)?.expect("saved").id;
            assert_eq!(
                all(tx)?,
                [one("Use npm.", "npm was slow", Some("Use yarn."))]
            );
            let pnpm = instead_of(second, "Use pnpm.", "yarn is old");
            let third = save(tx, pnpm)?.expect("saved").id;
            assert_eq!(
                all(tx)?,
                [
                    one("Use yarn.", "yarn is old", Some("Use pnpm.")),
                    one("Use npm.", "npm was slow", Some("Use pnpm.")),
                ]
            );
            drop_one(tx, "qa", third, "r", "any will do")?.expect("dropped");
            assert_eq!(
                all(tx)?,
                [
                    one("Use pnpm.", "any will do", None),
                    one("Use yarn.", "yarn is old", None),
                    one("Use npm.", "npm was slow", None),
                ]
            );
            assert_eq!(list(tx.conn(), "qa", 9)?, []);
            Ok(())
        });
        tried.await.unwrap();
    }

    #[tokio::test]
    async fn an_earlier_bots_all_go_and_no_other_bots() {
        let (_dir, store) = store().await;
        let tried = store.write(10, |tx| {
            two_runs(tx)?;
            learned(tx, "shop", "Use npm.")?;
            let marked = learned(tx, "web", "From a page.")?;
            change(tx, marked, "tainted = 1")?;
            save(tx, by_bot("developer", "Mine.", &[]))?.expect("room");

            earlier_bots(tx, "qa")?;
            assert_eq!(list(tx.conn(), "qa", 9)?, []);
            assert_eq!(matching::search(tx.conn(), "qa", "npm", None, 9)?, []);
            let went: Vec<_> = lately(tx.conn(), "qa", 10)?
                .into_iter()
                .map(|w| (w.memory.body, w.gone.how, w.gone.run))
                .collect();
            let gone = |body: &str| (body.to_string(), How::EarlierBot, None);
            assert_eq!(went, [gone("From a page."), gone("Use npm.")]);
            assert_eq!(list(tx.conn(), "developer", 9)?.len(), 1);
            Ok(())
        });
        let ((), events) = tried.await.unwrap();
        let last = events.last().expect("an event");
        assert_eq!(
            (&last.data["gone"], &last.data["gone_run"]),
            (&json!("earlier_bot"), &json!(null))
        );
    }

    #[tokio::test]
    async fn a_marked_run_drops_a_marked_one_only_and_a_clean_run_either() {
        let (_dir, store) = store().await;
        let tried = store.write(10, |tx| {
            two_runs(tx)?;
            for (run, marked, may) in [
                ("m", false, false),
                ("m", true, true),
                ("r", false, true),
                ("r", true, true),
            ] {
                let id = learned(tx, "shop", &format!("{run} {marked}"))?;
                if marked {
                    change(tx, id, "tainted = 1")?;
                }
                let dropped = drop_one(tx, "qa", id, run, "why")?.map(|m| m.id);
                let expected = if may { Ok(id) } else { Err(Refused::Unmarked) };
                assert_eq!(dropped, expected, "{run} {marked}");
                let gone = of_bot(tx.conn(), "qa", id)?.expect("read").gone;
                assert_eq!(gone.is_some(), may, "{run} {marked}");
            }
            Ok(())
        });
        tried.await.unwrap();
    }

    #[tokio::test]
    async fn at_500_the_lowest_score_goes_and_never_an_unmarked_one_for_a_marked_one() {
        use forge_core::memory::MAX_PER_BOT;
        let (_dir, store) = store().await;
        let tried = store.write(10, |tx| {
            two_runs(tx)?;
            for n in 0..MAX_PER_BOT {
                save(tx, by_bot("qa", &format!("note {n}"), &[]))?.expect("room");
            }
            // All but the third were used.
            tx.conn().execute(
                "UPDATE memories SET use_count = 1, last_used_at = 5 WHERE id != 3",
                [],
            )?;
            let how = |tx: &Tx<'_>, id| {
                let gone = of_bot(tx.conn(), "qa", id).map(|m| m.expect("kept").gone);
                gone.map(|gone| gone.map(|gone| gone.how))
            };
            let marked = |body| NewMemory {
                run: "m",
                ..by_bot("qa", body, &[])
            };

            assert_eq!(save(tx, marked("from a page"))?, Err(Refused::Full));
            assert_eq!(how(tx, 3)?, None, "nothing went for it");

            save(tx, by_bot("qa", "one more", &[]))?.expect("room is made");
            assert_eq!(how(tx, 3)?, Some(How::MadeRoom));

            // One that takes another's place needs no other to go.
            let instead = NewMemory {
                beside: Some(Beside::Replaces(4)),
                ..by_bot("qa", "note 3, again", &[])
            };
            save(tx, instead)?.expect("room");
            assert_eq!(how(tx, 4)?, Some(How::Replaced));
            assert_eq!(super::super::count(tx.conn(), "qa")?, MAX_PER_BOT);

            // The lowest score goes first, however much it was used.
            change(tx, 20, "score = 48, use_count = 9")?;
            save(tx, by_bot("qa", "yet another", &[]))?.expect("room is made");
            assert_eq!(how(tx, 20)?, Some(How::MadeRoom));

            // A marked one goes for a marked one, with a higher score or not.
            change(tx, 9, "tainted = 1, use_count = 7, score = 90")?;
            save(tx, marked("from a page"))?.expect("room is made");
            assert_eq!(how(tx, 9)?, Some(How::MadeRoom));
            assert_eq!(super::super::count(tx.conn(), "qa")?, MAX_PER_BOT);
            let other = save(tx, by_bot("developer", "mine", &[]))?;
            assert!(other.is_ok(), "per bot");
            Ok(())
        });
        tried.await.unwrap();
    }

    /// Both stand, so the one it names isn't the one that goes, though it's
    /// the least used.
    #[tokio::test]
    async fn at_500_one_that_says_the_same_as_another_never_pushes_that_one_out() {
        use forge_core::memory::MAX_PER_BOT;
        let (_dir, store) = store().await;
        let tried = store.write(10, |tx| {
            two_runs(tx)?;
            for n in 0..MAX_PER_BOT {
                save(tx, by_bot("qa", &format!("note {n}"), &[]))?.expect("room");
            }
            let same = |run, id| NewMemory {
                run,
                beside: Some(Beside::SameAs(id)),
                ..by_bot("qa", "the same", &[])
            };
            let stands = |tx: &Tx<'_>, id| {
                Ok::<_, crate::StoreError>(crate::memories::get(tx.conn(), id)?.is_some())
            };

            let saved = save(tx, same("r", 1))?.expect("room is made");
            assert_eq!(saved.same_as, Some(1));
            assert!(stands(tx, 1)?, "the one it names");
            assert!(!stands(tx, 2)?, "the next least used went");

            // The only marked one is the one it names: none may go for it.
            change(tx, 3, "tainted = 1")?;
            assert_eq!(save(tx, same("m", 3))?, Err(Refused::Full));
            assert!(stands(tx, 3)?);
            Ok(())
        });
        tried.await.unwrap();
    }
}
