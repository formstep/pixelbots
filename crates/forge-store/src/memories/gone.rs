//! Memories that are gone (ADR 67): replaced, dropped, let go to make room,
//! or deleted by you.
//!
//! No list, search or run has one, and its bot can read it by its number for
//! [`GONE_KEPT_MS`]. Then its text goes for good; the row stays, so that no
//! number is given out twice.

use super::{COLUMNS, FROM, LEAST_USED, Memory, Refused, event_data, may_touch, query, subject};
use crate::{Result, Tx, runs};
use forge_core::memory::GONE_KEPT_MS;
use rusqlite::params;
use serde_json::json;

/// How a memory went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum How {
    /// Another took its place.
    Replaced,
    /// Its bot dropped it.
    Dropped,
    /// It was the least used when its bot saved one too many.
    MadeRoom,
    /// You deleted it.
    Deleted,
}

impl How {
    const ALL: [Self; 4] = [Self::Replaced, Self::Dropped, Self::MadeRoom, Self::Deleted];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Replaced => "replaced",
            Self::Dropped => "dropped",
            Self::MadeRoom => "made_room",
            Self::Deleted => "deleted",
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
    /// Why its bot dropped it. Why one was replaced, the other says.
    pub why: Option<String>,
    /// The number of the run it went in, and that one's card.
    pub run: Option<i64>,
    pub card: Option<i64>,
    /// The one that took its place.
    pub replaced_by: Option<i64>,
}

/// What a run lets go of a memory for.
#[derive(Debug, Clone, Copy)]
pub(super) struct Going<'a> {
    pub how: How,
    /// The run's id; `None` for you.
    pub run: Option<&'a str>,
    pub why: Option<&'a str>,
}

/// Delete a memory, as you do; announced as `memory.deleted`.
pub fn delete(tx: &mut Tx<'_>, id: i64) -> Result<Memory> {
    let memory = super::must_get(tx.conn(), id)?;
    let yours = Going {
        how: How::Deleted,
        run: None,
        why: None,
    };
    go(tx, &memory, yours)?;
    Ok(memory)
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

/// Let the least used of `bot`'s memories go for a new one, which is
/// `marked` or not: a marked one takes no unmarked one's place. The one it's
/// the `same_as` stays, as both stand. Whether one went.
pub(super) fn make_room(
    tx: &mut Tx<'_>,
    bot: &str,
    marked: bool,
    same_as: Option<i64>,
    run: Option<&str>,
) -> Result<bool> {
    let least = query(
        tx.conn(),
        &format!(
            "SELECT {COLUMNS} FROM {FROM}
             WHERE m.bot_id = ?1 AND m.deleted_at IS NULL AND (m.tainted = 1 OR ?2 = 0)
                 AND m.id IS NOT ?3
             ORDER BY {LEAST_USED} LIMIT 1"
        ),
        params![bot, marked, same_as],
    )?;
    let Some(least) = least.first() else {
        return Ok(false);
    };
    let made_room = Going {
        how: How::MadeRoom,
        run,
        why: None,
    };
    go(tx, least, made_room)?;
    Ok(true)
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memories::tests::{by_bot, change, learned};
    use crate::memories::{Beside, NewMemory, matching, of_bot, save};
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

    /// Yours that you deleted before there was a limit too.
    #[tokio::test]
    async fn after_30_days_the_words_go_for_good_and_the_number_isnt_used_again() {
        let (_dir, store) = store().await;
        let kept = store.write(10, |tx| {
            insert_run(tx, "r")?;
            learned(tx, "shop", "Stays.")?;
            let deleted = learned(tx, "shop", "The deleted zebra.")?;
            delete(tx, deleted)?;
            let dropped = learned(tx, "shop", "The dropped zebra.")?;
            drop_one(tx, "qa", dropped, "r", "a zebra")?.expect("dropped");
            Ok(())
        });
        kept.await.unwrap();
        let day_29 = store.write(9 + GONE_KEPT_MS, purge).await.unwrap().0;
        assert_eq!(day_29, 0);
        let read = store.read(|c| of_bot(c, "qa", 3)).await.unwrap();
        assert!(read.is_some());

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
    async fn at_500_the_least_used_goes_and_never_an_unmarked_one_for_a_marked_one() {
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
                by: crate::memories::By::Run("m", crate::memories::For::ItsProject),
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

            // A marked one goes for a marked one, used more or not.
            change(tx, 9, "tainted = 1, use_count = 7")?;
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
        use crate::memories::{By, For};
        use forge_core::memory::MAX_PER_BOT;
        let (_dir, store) = store().await;
        let tried = store.write(10, |tx| {
            two_runs(tx)?;
            for n in 0..MAX_PER_BOT {
                save(tx, by_bot("qa", &format!("note {n}"), &[]))?.expect("room");
            }
            let same = |run, id| NewMemory {
                by: By::Run(run, For::ItsProject),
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
