//! Which of a bot's memories share words with a text (full-text search,
//! `memories_fts`).
//!
//! Those a run is given, those a search finds, and those that are like a new
//! one. No model compares them. What's gone is never among them.

use super::{COLUMNS, FROM, Memory, query};
use crate::Result;
use forge_core::words::telling;
use rusqlite::{Connection, Params, params};

/// The most of its project's memories a run is given.
const OF_ITS_PROJECT: usize = 8;
/// The most of the others a run is given.
const OF_NO_PROJECT: usize = 4;
/// The most marked ones a run is told of.
const MARKED: usize = 4;
/// The most words of a request that are looked for.
const REQUEST_WORDS: usize = 16;
/// The most a bot is shown that are like a new one.
const ALIKE: usize = 3;

/// A memory found for a run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub memory: Memory,
    /// Whether it shares words with what the run is asked. One that doesn't
    /// is there because there was room.
    pub fits: bool,
}

/// Which of those that share words come first.
#[derive(Debug, Clone, Copy)]
enum First {
    /// The best match.
    Match,
    /// The highest score, and of those the best match.
    Score,
}

impl First {
    fn order(self) -> &'static str {
        match self {
            Self::Match => "bm25(memories_fts), m.updated_at DESC, m.id DESC",
            Self::Score => "m.score DESC, bm25(memories_fts), m.updated_at DESC, m.id DESC",
        }
    }
}

/// What a bot's memory has for a run, the best first in each.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ForRun {
    /// Its project's.
    pub project: Vec<Found>,
    /// Those for every project, and those whose project isn't known.
    pub others: Vec<Found>,
    /// Those of either that fit and are marked: the run is told that they're
    /// there, and not what they say (ADR 67).
    pub marked: Vec<Memory>,
}

/// `bot`'s memories that share words with `text`, the best match first
/// and, among equals, the newest; written since `since_ms`, if given.
/// Nothing for a text with no words.
pub fn search(
    conn: &Connection,
    bot: &str,
    text: &str,
    since_ms: Option<i64>,
    limit: u32,
) -> Result<Vec<Memory>> {
    let since = since_ms.unwrap_or(i64::MIN);
    let kept = "m.bot_id = ?2 AND m.updated_at >= ?3";
    match any_of(text) {
        Some(words) => {
            let given = params![words, bot, since];
            fitting(conn, kept, given, First::Match, limit)
        }
        None => Ok(Vec::new()),
    }
}

/// `bot`'s memories for a run in `project` that's asked `request`: up to 8
/// of that project's, up to 4 others, and up to 4 marked ones to tell of.
///
/// In each, those that share words with the request come first, the highest
/// score first; in the first two, the highest scores of the rest fill the
/// room. One whose project isn't known is there only if it fits.
pub fn for_run(conn: &Connection, bot: &str, project: &str, request: &str) -> Result<ForRun> {
    let words = any_of(request);
    let marked = match &words {
        Some(words) => fitting(
            conn,
            "m.bot_id = ?2 AND (m.project = ?3 OR m.project IS NULL) AND m.tainted = 1",
            params![words, bot, project],
            First::Score,
            MARKED,
        )?,
        None => Vec::new(),
    };
    // One for every project names none, as one whose project isn't known.
    Ok(ForRun {
        project: group(conn, bot, Some(project), words.as_deref(), OF_ITS_PROJECT)?,
        others: group(conn, bot, None, words.as_deref(), OF_NO_PROJECT)?,
        marked,
    })
}

/// At most `limit` of `bot`'s unmarked memories that name `project`, or none,
/// as [`for_run`] orders them.
fn group(
    conn: &Connection,
    bot: &str,
    project: Option<&str>,
    words: Option<&str>,
    limit: usize,
) -> Result<Vec<Found>> {
    let kept = "m.bot_id = ?2 AND m.project IS ?3 AND m.tainted = 0";
    let fit = match words {
        Some(words) => {
            let given = params![words, bot, project];
            fitting(conn, kept, given, First::Score, limit)?
        }
        None => Vec::new(),
    };
    // Some of the highest may fit, and be there already: with those, there
    // are still enough to fill the room.
    let highest = query(
        conn,
        &format!(
            "SELECT {COLUMNS} FROM {FROM}
             WHERE m.bot_id = ?1 AND m.project IS ?2 AND m.tainted = 0 AND m.deleted_at IS NULL
               AND (m.general = 1 OR m.project IS NOT NULL)
             ORDER BY m.score DESC, m.updated_at DESC, m.id DESC LIMIT {limit}"
        ),
        params![bot, project],
    )?;
    let mut found: Vec<Found> = Vec::new();
    let fit = fit.into_iter().map(|memory| (memory, true));
    let highest = highest.into_iter().map(|memory| (memory, false));
    for (memory, fits) in fit.chain(highest) {
        if found.len() < limit && found.iter().all(|f| f.memory.id != memory.id) {
            found.push(Found { memory, fits });
        }
    }
    Ok(found)
}

/// At most `limit` memories that match `?1` (from [`any_of`]) and are as
/// `kept` says, ordered by what comes `first`, and then the newest first.
fn fitting(
    conn: &Connection,
    kept: &str,
    params: impl Params,
    first: First,
    limit: impl std::fmt::Display,
) -> Result<Vec<Memory>> {
    query(
        conn,
        &format!(
            "SELECT {COLUMNS} FROM {FROM} JOIN memories_fts f ON f.rowid = m.id
             WHERE memories_fts MATCH ?1 AND {kept} AND m.deleted_at IS NULL
             ORDER BY {} LIMIT {limit}",
            first.order()
        ),
        params,
    )
}

/// Up to 3 of `bot`'s memories, of any project, whose text has at least half
/// the words of `body`, the most first.
pub fn alike(conn: &Connection, bot: &str, body: &str) -> Result<Vec<Memory>> {
    let words = telling(body);
    // Each looked for by itself, in the text and not the tags.
    let each: Vec<String> = words.iter().map(|w| format!("body : \"{w}\"")).collect();
    query(
        conn,
        &format!(
            "SELECT {COLUMNS} FROM {FROM} JOIN (
                 SELECT f.rowid AS id, COUNT(*) AS words
                 FROM json_each(?1) w CROSS JOIN memories_fts f
                 WHERE memories_fts MATCH w.value GROUP BY f.rowid
             ) shared ON shared.id = m.id
             WHERE m.bot_id = ?2 AND m.deleted_at IS NULL
               AND shared.words * 2 >= json_array_length(?1)
             ORDER BY shared.words DESC, m.updated_at DESC, m.id DESC LIMIT {ALIKE}"
        ),
        params![serde_json::json!(each).to_string(), bot],
    )
}

/// What full-text search looks for in `text`: any of its first words, each
/// quoted. `None` if it has none.
fn any_of(text: &str) -> Option<String> {
    let words = telling(text).into_iter().take(REQUEST_WORDS);
    let quoted: Vec<String> = words.map(|w| format!("\"{w}\"")).collect();
    (!quoted.is_empty()).then(|| quoted.join(" OR "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memories::tests::{by_bot, change, learned, tags, told};
    use crate::memories::{For, NewMemory, Whose, save};
    use crate::testing::{insert_run, store};

    /// What qa is given in `project` for "database", and whether each fits.
    async fn given(
        store: &crate::Store,
        project: &'static str,
    ) -> (Vec<(String, bool)>, Vec<(String, bool)>) {
        let found = store.read(move |c| for_run(c, "qa", project, "the database?"));
        let found = found.await.unwrap();
        let said = |found: Vec<Found>| {
            let each = found.into_iter().map(|f| (f.memory.body, f.fits));
            each.collect::<Vec<_>>()
        };
        (said(found.project), said(found.others))
    }

    #[tokio::test]
    async fn a_run_has_its_projects_memories_and_the_general_ones_and_no_other_projects() {
        let (_dir, store) = store().await;
        let kept = store.write(10, |tx| {
            learned(tx, "shop", "The database is Postgres.")?;
            learned(tx, "shop", "Orders export at night.")?;
            learned(tx, "web", "The database is SQLite.")?;
            told(tx, "Say what you ran.")?;
            insert_run(tx, "r")?;
            let every = NewMemory {
                kept_for: For::EveryProject,
                ..by_bot("qa", "Never drop a database.", &[])
            };
            let every = save(tx, every)?.expect("room");
            assert_eq!(
                (every.whose, every.run.is_some()),
                (Whose::EveryProject, true)
            );
            Ok(())
        });
        kept.await.unwrap();
        let is = |body: &str, fits| (body.to_string(), fits);
        let general = vec![
            is("Never drop a database.", true),
            is("Say what you ran.", false),
        ];
        assert_eq!(
            given(&store, "shop").await,
            (
                vec![
                    is("The database is Postgres.", true),
                    is("Orders export at night.", false),
                ],
                general.clone()
            )
        );
        let web = vec![is("The database is SQLite.", true)];
        assert_eq!(given(&store, "web").await, (web, general.clone()));
        assert_eq!(given(&store, "new").await, (Vec::new(), general));
    }

    /// Forge doesn't guess what one from an unknown project is about.
    #[tokio::test]
    async fn one_of_no_known_project_is_there_only_if_it_fits() {
        let (_dir, store) = store().await;
        let kept = store.write(10, |tx| {
            for body in ["The old database.", "The old shoes."] {
                let id = learned(tx, "shop", body)?;
                change(tx, id, "project = NULL")?;
            }
            Ok(())
        });
        kept.await.unwrap();
        let (project, others) = given(&store, "shop").await;
        assert_eq!(project, []);
        assert_eq!(others, [("The old database.".to_string(), true)]);
    }

    /// Of its project and of none that's known, and no other project's.
    #[tokio::test]
    async fn a_marked_one_is_never_given_and_told_of_only_if_it_fits() {
        let (_dir, store) = store().await;
        let kept = store.write(10, |tx| {
            for (project, body, changed) in [
                ("shop", "A page on the database.", "tainted = 1"),
                ("shop", "A page on shoes.", "tainted = 1"),
                ("web", "Another database.", "tainted = 1"),
                ("web", "An old database.", "tainted = 1, project = NULL"),
            ] {
                let id = learned(tx, project, body)?;
                change(tx, id, changed)?;
            }
            Ok(())
        });
        kept.await.unwrap();
        assert_eq!(given(&store, "shop").await, (Vec::new(), Vec::new()));
        let found = store.read(|c| for_run(c, "qa", "shop", "the database?"));
        let mut marked: Vec<i64> = found.await.unwrap().marked.iter().map(|m| m.id).collect();
        marked.sort_unstable();
        assert_eq!(marked, [1, 4]);

        let more = store.write(11, |tx| {
            for n in 0..5 {
                let id = learned(tx, "shop", &format!("database {n}"))?;
                change(tx, id, "tainted = 1")?;
            }
            Ok(())
        });
        more.await.unwrap();
        let found = store.read(|c| for_run(c, "qa", "shop", "the database?"));
        assert_eq!(found.await.unwrap().marked.len(), 4);
    }

    /// Whenever it was written and however well it matches (ADR 67, point 5).
    #[tokio::test]
    async fn the_highest_score_comes_first_among_those_that_fit_and_among_the_rest() {
        let (_dir, store) = store().await;
        let kept = store.write(10, |tx| {
            for (score, body) in [
                (70, "Export the database at night, with all its tables."),
                (50, "The database."),
                (60, "Say it."),
                (90, "Shoes."),
            ] {
                let id = learned(tx, "shop", body)?;
                change(tx, id, &format!("score = {score}"))?;
            }
            Ok(())
        });
        kept.await.unwrap();
        let (project, _) = given(&store, "shop").await;
        let is = |body: &str, fits| (body.to_string(), fits);
        assert_eq!(
            project,
            [
                is("Export the database at night, with all its tables.", true),
                is("The database.", true),
                is("Shoes.", false),
                is("Say it.", false),
            ]
        );
        let found = store.read(|c| search(c, "qa", "the database", None, 9));
        let found = found.await.unwrap();
        assert_eq!(found[0].body, "The database.", "a search has its own order");
    }

    /// Those that fit first, whenever they were written, then the newest of
    /// the rest, as all have the same score.
    #[tokio::test]
    async fn a_run_has_at_most_8_of_its_project_and_4_others() {
        let (_dir, store) = store().await;
        for n in 0..12 {
            let kept = store.write(n, move |tx| {
                let of_it = if n == 1 { "database" } else { "note" };
                learned(tx, "shop", &format!("{of_it} {n}"))?;
                told(tx, &format!("{of_it} {n}"))
            });
            kept.await.unwrap();
        }
        let (project, others) = given(&store, "shop").await;
        let bodies = |found: Vec<(String, bool)>| {
            let each = found.into_iter().map(|(body, _)| body);
            each.collect::<Vec<_>>().join(", ")
        };
        assert_eq!(
            bodies(project),
            "database 1, note 11, note 10, note 9, note 8, note 7, note 6, note 5"
        );
        assert_eq!(bodies(others), "database 1, note 11, note 10, note 9");
    }

    #[tokio::test]
    async fn memories_are_found_by_their_words_for_their_bot_only() {
        let (_dir, store) = store().await;
        let seed = tags(&["db"]);
        let none = Vec::new();
        let ((), events) = store
            .write(10, move |tx| {
                insert_run(tx, "r")?;
                save(
                    tx,
                    by_bot("qa", "Seed the test database before the tests.", &seed),
                )?
                .expect("saved");
                save(
                    tx,
                    by_bot("qa", "The checkout page is flaky on Mondays.", &none),
                )?
                .expect("saved");
                save(
                    tx,
                    by_bot("developer", "The database is Postgres 16.", &none),
                )?
                .expect("saved");
                Ok(())
            })
            .await
            .unwrap();
        assert_eq!(
            events.iter().filter(|e| e.kind == "memory.saved").count(),
            3
        );
        let found = |bot: &'static str, text: &'static str| {
            let store = store.clone();
            async move {
                store
                    .read(move |c| search(c, bot, text, None, 10))
                    .await
                    .unwrap()
                    .into_iter()
                    .map(|m| m.body)
                    .collect::<Vec<_>>()
            }
        };
        // Stemmed, any word, tags too; never another bot's.
        assert_eq!(
            found("qa", "why do the tests fail? database seeding").await,
            ["Seed the test database before the tests."]
        );
        assert_eq!(
            found("qa", "db").await,
            ["Seed the test database before the tests."]
        );
        assert_eq!(found("qa", "postgres").await, Vec::<String>::new());
        // Query syntax in a request is read as words.
        assert_eq!(
            found("qa", "checkout\" OR body:* NEAR(").await,
            ["The checkout page is flaky on Mondays."]
        );
        assert_eq!(found("qa", "?! -").await, Vec::<String>::new());
    }

    #[tokio::test]
    async fn one_is_like_another_if_it_shares_half_its_words() {
        let (_dir, store) = store().await;
        let kept = store.write(10, |tx| {
            learned(tx, "shop", "The tests need Postgres.")?;
            learned(tx, "web", "Use pnpm for the scripts, never npm.")?;
            let gone = learned(tx, "shop", "Tests need Redis.")?;
            insert_run(tx, "r")?;
            crate::memories::gone::drop_one(tx, "qa", gone, "r", "no")?.expect("dropped");
            save(tx, by_bot("developer", "Tests need Postgres.", &[]))?.expect("room");
            save(tx, by_bot("qa", "Say it.", &tags(&["postgres", "tests"])))?.expect("room");
            Ok(())
        });
        kept.await.unwrap();
        let like = |body: &'static str| {
            let store = store.clone();
            async move {
                let found = store.read(move |c| alike(c, "qa", body)).await.unwrap();
                found.into_iter().map(|m| m.id).collect::<Vec<_>>()
            }
        };
        // Two of its four words, however they end, in any project.
        assert_eq!(like("Test with Postgres on port 5432").await, [1]);
        assert_eq!(like("The npm scripts are gone, forever").await, [2]);
        // One of three isn't half. Nor do tags count, or what's gone.
        assert_eq!(like("Postgres listens elsewhere").await, [0; 0]);
        assert_eq!(like("the, of \" OR body:*").await, [0; 0]);

        let more = store.write(11, |tx| {
            for n in 0..4 {
                learned(tx, "shop", &format!("Tests need Postgres and thing{n}."))?;
            }
            Ok(())
        });
        more.await.unwrap();
        assert_eq!(like("Tests need Postgres, thing2").await, [8, 9, 7]);
    }
}
