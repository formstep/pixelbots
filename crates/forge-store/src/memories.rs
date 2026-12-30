//! Memories (spec §5.3, Appendix A `memories`): a bot's private notes,
//! found by full-text search over their text and tags (`memories_fts`).
//!
//! Each records whose it is ([`Whose`]), the run that saved it, and whether
//! that had read untrusted text by then (`tainted`, shown as `!`). A deleted
//! memory is kept out of every list and search. Texts are checked before they
//! come here (`forge_core::memory::checked`), and so is whether a run may
//! save one for every project.

use crate::{Result, Tx};
use forge_core::memory::MAX_PER_BOT;
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde_json::json;

/// The most of its project's memories a run is given.
const OF_ITS_PROJECT: usize = 8;
/// The most of the others a run is given.
const OF_NO_PROJECT: usize = 4;

/// Which projects a memory is for (ADR 67).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Whose {
    /// The one of the run that saved it.
    Project(String),
    EveryProject,
    /// A bot saved it before its project was kept.
    NotKnown,
}

/// A memory as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Memory {
    pub id: i64,
    pub bot: String,
    pub body: String,
    pub tags: Vec<String>,
    /// The run that saved it, by id and number; `None` if you wrote it.
    pub source_run_id: Option<String>,
    pub run: Option<i64>,
    pub whose: Whose,
    pub tainted: bool,
    /// `bot` or `you`.
    pub created_by: String,
    /// Who of you last wrote it, if you did: your handle, or `you`.
    pub user_actor_id: Option<String>,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
    pub last_used_at_ms: Option<i64>,
    pub use_count: i64,
}

/// A memory to save.
#[derive(Debug, Clone, Copy)]
pub struct NewMemory<'a> {
    pub bot: &'a str,
    pub body: &'a str,
    pub tags: &'a [String],
    pub by: By<'a>,
}

/// Who saves a memory.
#[derive(Debug, Clone, Copy)]
pub enum By<'a> {
    /// The run with this id, whose taint it takes (spec §16.1).
    Run(&'a str, For),
    /// You: your handle, or `you`. It's for every project.
    You(&'a str),
}

/// What a run saves a memory for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum For {
    /// The project the run is in.
    ItsProject,
    EveryProject,
}

/// A memory found for a run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub memory: Memory,
    /// Whether it shares words with what the run is asked. One that doesn't
    /// is there because there was room.
    pub fits: bool,
}

/// What a bot's memory has for a run, the best first in each.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ForRun {
    /// Its project's.
    pub project: Vec<Found>,
    /// Those for every project, and those whose project isn't known.
    pub others: Vec<Found>,
}

/// The bot keeps [`MAX_PER_BOT`] memories already.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Full;

const COLUMNS: &str = "m.id, m.bot_id, m.body, m.tags, m.source_run_id, r.number, m.tainted, \
     m.created_by, m.user_actor_id, m.created_at, m.updated_at, m.last_used_at, m.use_count, \
     m.project, m.general";
const FROM: &str = "memories m LEFT JOIN runs r ON r.id = m.source_run_id";

fn from_row(r: &Row<'_>) -> rusqlite::Result<Memory> {
    let tags: String = r.get(3)?;
    let whose = match (r.get(14)?, r.get(13)?) {
        (true, _) => Whose::EveryProject,
        (false, Some(project)) => Whose::Project(project),
        (false, None) => Whose::NotKnown,
    };
    Ok(Memory {
        id: r.get(0)?,
        bot: r.get(1)?,
        body: r.get(2)?,
        tags: tags.split_whitespace().map(String::from).collect(),
        source_run_id: r.get(4)?,
        run: r.get(5)?,
        whose,
        tainted: r.get(6)?,
        created_by: r.get(7)?,
        user_actor_id: r.get(8)?,
        created_at_ms: r.get(9)?,
        updated_at_ms: r.get(10)?,
        last_used_at_ms: r.get(11)?,
        use_count: r.get(12)?,
    })
}

fn event_data(m: &Memory) -> serde_json::Value {
    json!({
        "id": m.id,
        "bot": m.bot,
        "run": m.run,
        "tainted": m.tainted,
        "created_by": m.created_by,
    })
}

/// Save a memory, unless its bot keeps [`MAX_PER_BOT`] already; announced
/// as `memory.saved`.
pub fn save(tx: &mut Tx<'_>, new: NewMemory<'_>) -> Result<Result<Memory, Full>> {
    if count(tx.conn(), new.bot)? >= MAX_PER_BOT {
        return Ok(Err(Full));
    }
    let (run, you, created_by, kept_for) = match new.by {
        By::Run(run, kept_for) => (Some(run), None, "bot", kept_for),
        By::You(you) => (None, Some(you), "you", For::EveryProject),
    };
    let tainted = match run {
        Some(run) => crate::runs::tainted(tx.conn(), run)?,
        None => false,
    };
    let now = tx.now_ms();
    tx.conn().execute(
        "INSERT INTO memories (bot_id, user_actor_id, body, tags, source_run_id, tainted,
             created_by, created_at, updated_at, general, project)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8, ?9,
             CASE WHEN ?9 THEN NULL ELSE (SELECT project FROM runs WHERE id = ?5) END)",
        params![
            new.bot,
            you,
            new.body,
            new.tags.join(" "),
            run,
            tainted,
            created_by,
            now,
            kept_for == For::EveryProject
        ],
    )?;
    let id = tx.conn().last_insert_rowid();
    let saved = must_get(tx.conn(), id)?;
    tx.event("memory.saved", &subject(id), event_data(&saved))?;
    Ok(Ok(saved))
}

/// A memory that isn't deleted.
pub fn get(conn: &Connection, id: i64) -> Result<Option<Memory>> {
    Ok(conn
        .query_row(
            &format!("SELECT {COLUMNS} FROM {FROM} WHERE m.id = ?1 AND m.deleted_at IS NULL"),
            [id],
            from_row,
        )
        .optional()?)
}

fn must_get(conn: &Connection, id: i64) -> Result<Memory> {
    get(conn, id)?.ok_or_else(|| crate::StoreError::NotFound(format!("there's no memory {id}")))
}

/// How many memories `bot` keeps.
pub fn count(conn: &Connection, bot: &str) -> Result<usize> {
    let n: i64 = conn.query_row(
        "SELECT COUNT(*) FROM memories WHERE bot_id = ?1 AND deleted_at IS NULL",
        [bot],
        |r| r.get(0),
    )?;
    Ok(usize::try_from(n).unwrap_or(usize::MAX))
}

/// `bot`'s memories, the last written first.
pub fn list(conn: &Connection, bot: &str, limit: u32) -> Result<Vec<Memory>> {
    query(
        conn,
        &format!(
            "SELECT {COLUMNS} FROM {FROM} WHERE m.bot_id = ?1 AND m.deleted_at IS NULL
             ORDER BY m.updated_at DESC, m.id DESC LIMIT ?2"
        ),
        params![bot, limit],
    )
}

/// `bot`'s least used memories, to prune: never used first, then the
/// fewest uses, then the longest unused.
pub fn least_used(conn: &Connection, bot: &str, limit: u32) -> Result<Vec<Memory>> {
    query(
        conn,
        &format!(
            "SELECT {COLUMNS} FROM {FROM} WHERE m.bot_id = ?1 AND m.deleted_at IS NULL
             ORDER BY m.use_count, COALESCE(m.last_used_at, m.created_at), m.id LIMIT ?2"
        ),
        params![bot, limit],
    )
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
    let Some(words) = match_query(text) else {
        return Ok(Vec::new());
    };
    query(
        conn,
        &format!(
            "SELECT {COLUMNS} FROM {FROM} JOIN memories_fts f ON f.rowid = m.id
             WHERE memories_fts MATCH ?1 AND m.bot_id = ?2 AND m.deleted_at IS NULL
               AND m.updated_at >= ?3
             ORDER BY bm25(memories_fts), m.updated_at DESC LIMIT ?4"
        ),
        params![words, bot, since_ms.unwrap_or(i64::MIN), limit],
    )
}

/// `bot`'s memories for a run in `project` that's asked `request`: up to 8
/// of that project's, and up to 4 others.
///
/// In each, those that share words with the request come first, the best
/// match and then the newest first; the newest of the rest fill the room.
///
/// One whose project isn't known is there only if it fits. So is a marked
/// one: it taints the run, which nothing asked for if it doesn't.
pub fn for_run(conn: &Connection, bot: &str, project: &str, request: &str) -> Result<ForRun> {
    // One for every project names none, as one whose project isn't known.
    Ok(ForRun {
        project: group(conn, bot, Some(project), request, OF_ITS_PROJECT)?,
        others: group(conn, bot, None, request, OF_NO_PROJECT)?,
    })
}

/// At most `limit` of `bot`'s memories that name `project`, or none, as
/// [`for_run`] orders them.
fn group(
    conn: &Connection,
    bot: &str,
    project: Option<&str>,
    request: &str,
    limit: usize,
) -> Result<Vec<Found>> {
    let kept = "m.bot_id = ?1 AND m.project IS ?2 AND m.deleted_at IS NULL";
    let fitting = match match_query(request) {
        Some(words) => query(
            conn,
            &format!(
                "SELECT {COLUMNS} FROM {FROM} JOIN memories_fts f ON f.rowid = m.id
                 WHERE memories_fts MATCH ?3 AND {kept}
                 ORDER BY bm25(memories_fts), m.updated_at DESC, m.id DESC LIMIT {limit}"
            ),
            params![bot, project, words],
        )?,
        None => Vec::new(),
    };
    // Some of the newest may fit, and be there already: with those, there
    // are still enough to fill the room.
    let newest = query(
        conn,
        &format!(
            "SELECT {COLUMNS} FROM {FROM}
             WHERE {kept} AND m.tainted = 0 AND (m.general = 1 OR m.project IS NOT NULL)
             ORDER BY m.updated_at DESC, m.id DESC LIMIT {limit}"
        ),
        params![bot, project],
    )?;
    let mut found: Vec<Found> = Vec::new();
    let fitting = fitting.into_iter().map(|memory| (memory, true));
    let newest = newest.into_iter().map(|memory| (memory, false));
    for (memory, fits) in fitting.chain(newest) {
        if found.len() < limit && found.iter().all(|f| f.memory.id != memory.id) {
            found.push(Found { memory, fits });
        }
    }
    Ok(found)
}

fn query(conn: &Connection, sql: &str, params: impl rusqlite::Params) -> Result<Vec<Memory>> {
    let mut st = conn.prepare_cached(sql)?;
    let rows = st.query_map(params, from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Words too common to say what a text is about.
const STOP_WORDS: &[&str] = &[
    "a", "about", "after", "all", "also", "am", "an", "and", "any", "are", "as", "at", "be",
    "been", "before", "but", "by", "can", "could", "did", "do", "does", "for", "from", "had",
    "has", "have", "he", "her", "here", "his", "how", "if", "in", "into", "is", "it", "its",
    "just", "me", "my", "no", "not", "now", "of", "on", "or", "our", "out", "please", "she", "so",
    "some", "than", "that", "the", "their", "them", "then", "there", "these", "they", "this",
    "those", "to", "up", "us", "was", "we", "were", "what", "when", "where", "which", "who", "why",
    "will", "with", "would", "you", "your",
];

/// What full-text search looks for in `text`: each of its first 16
/// distinct words that aren't too common, quoted so nothing in it is read
/// as query syntax, any of them matching.
fn match_query(text: &str) -> Option<String> {
    let mut words: Vec<String> = Vec::new();
    for word in text.split(|c: char| !c.is_alphanumeric()) {
        let word = word.to_lowercase();
        if word.chars().count() >= 2
            && !STOP_WORDS.contains(&word.as_str())
            && !words.contains(&word)
        {
            words.push(word);
        }
        if words.len() == 16 {
            break;
        }
    }
    (!words.is_empty()).then(|| {
        words
            .iter()
            .map(|w| format!("\"{w}\""))
            .collect::<Vec<_>>()
            .join(" OR ")
    })
}

/// Replace a memory's text, and its tags unless `tags` is `None`, with
/// yours (`you`: your handle, or `you`); announced as `memory.updated`.
/// Where it came from, and its mark, stay.
pub fn update(
    tx: &mut Tx<'_>,
    id: i64,
    body: &str,
    tags: Option<&[String]>,
    you: &str,
) -> Result<Memory> {
    let changed = tx.conn().execute(
        "UPDATE memories SET body = ?2, tags = COALESCE(?3, tags), user_actor_id = ?4,
             updated_at = ?5
         WHERE id = ?1 AND deleted_at IS NULL",
        params![id, body, tags.map(|t| t.join(" ")), you, tx.now_ms()],
    )?;
    if changed == 0 {
        return Err(crate::StoreError::NotFound(format!(
            "there's no memory {id}"
        )));
    }
    let updated = must_get(tx.conn(), id)?;
    tx.event("memory.updated", &subject(id), event_data(&updated))?;
    Ok(updated)
}

/// Delete a memory; announced as `memory.deleted`.
pub fn delete(tx: &mut Tx<'_>, id: i64) -> Result<Memory> {
    let gone = must_get(tx.conn(), id)?;
    tx.conn().execute(
        "UPDATE memories SET deleted_at = ?2 WHERE id = ?1",
        params![id, tx.now_ms()],
    )?;
    tx.event("memory.deleted", &subject(id), event_data(&gone))?;
    Ok(gone)
}

/// The memories a run was given: each used once more, now.
pub fn used(tx: &mut Tx<'_>, ids: &[i64]) -> Result<()> {
    let now = tx.now_ms();
    for id in ids {
        tx.conn().execute(
            "UPDATE memories SET use_count = use_count + 1, last_used_at = ?2 WHERE id = ?1",
            params![id, now],
        )?;
    }
    Ok(())
}

fn subject(id: i64) -> String {
    format!("memory:{id}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{insert_run, store};

    fn tags(t: &[&str]) -> Vec<String> {
        t.iter().map(|s| (*s).to_string()).collect()
    }

    fn by_bot<'a>(bot: &'a str, body: &'a str, tags: &'a [String]) -> NewMemory<'a> {
        NewMemory {
            bot,
            body,
            tags,
            by: By::Run("r", For::ItsProject),
        }
    }

    /// Saves for qa what it learned in a run of `project`, a new one each time.
    fn learned(tx: &mut Tx<'_>, project: &str, body: &str) -> Result<i64> {
        let id = format!("{project}: {body}");
        insert_run(tx, &id)?;
        let of = "UPDATE runs SET project = ?2 WHERE id = ?1";
        tx.conn().execute(of, [id.as_str(), project])?;
        let by = By::Run(&id, For::ItsProject);
        let new = NewMemory {
            by,
            ..by_bot("qa", body, &[])
        };
        Ok(save(tx, new)?.expect("room").id)
    }

    /// Saves for qa what's for every project.
    fn told(tx: &mut Tx<'_>, body: &str) -> Result<i64> {
        let new = NewMemory {
            by: By::You("onur"),
            ..by_bot("qa", body, &[])
        };
        Ok(save(tx, new)?.expect("room").id)
    }

    /// What qa is given in `project` for "database", and whether each fits.
    async fn given(
        store: &crate::Store,
        project: &'static str,
    ) -> (Vec<(String, bool)>, Vec<(String, bool)>) {
        let found = store.read(move |c| for_run(c, "qa", project, "the database?"));
        let ForRun { project, others } = found.await.unwrap();
        let said = |found: Vec<Found>| {
            let each = found.into_iter().map(|f| (f.memory.body, f.fits));
            each.collect::<Vec<_>>()
        };
        (said(project), said(others))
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
                by: By::Run("r", For::EveryProject),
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

    /// What nothing asked for must not taint a run, and Forge doesn't guess
    /// what one from an unknown project is about.
    #[tokio::test]
    async fn one_thats_marked_or_of_no_known_project_is_there_only_if_it_fits() {
        let (_dir, store) = store().await;
        let kept = store.write(10, |tx| {
            for (body, change) in [
                ("A page on the database.", "tainted = 1"),
                ("A page on shoes.", "tainted = 1"),
                ("The old database.", "project = NULL"),
                ("The old shoes.", "project = NULL"),
            ] {
                let id = learned(tx, "shop", body)?;
                let sql = format!("UPDATE memories SET {change} WHERE id = ?1");
                tx.conn().execute(&sql, [id])?;
            }
            Ok(())
        });
        kept.await.unwrap();
        let (project, others) = given(&store, "shop").await;
        assert_eq!(project, [("A page on the database.".to_string(), true)]);
        assert_eq!(others, [("The old database.".to_string(), true)]);
    }

    /// The best match first, whenever it was written, then the newest.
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
        let mine = store.read(|c| list(c, "qa", 10)).await.unwrap();
        assert_eq!(mine.len(), 2);
        assert_eq!(mine[0].run, Some(1), "with the run that saved it");
        assert!(matches!(mine[0].whose, Whose::Project(_)), "that run's");
        assert_eq!(mine[0].created_by, "bot");
    }

    #[tokio::test]
    async fn an_edit_is_searched_a_deleted_one_is_gone_and_use_orders_pruning() {
        let (_dir, store) = store().await;
        let none = Vec::new();
        let (ids, _) = store
            .write(10, move |tx| {
                insert_run(tx, "r")?;
                let mut ids = Vec::new();
                for body in ["alpha note", "beta note", "gamma note"] {
                    ids.push(save(tx, by_bot("qa", body, &none))?.expect("saved").id);
                }
                Ok(ids)
            })
            .await
            .unwrap();
        let (a, b, c) = (ids[0], ids[1], ids[2]);
        let ((), events) = store
            .write(20, move |tx| {
                let edited = update(tx, a, "omega note", Some(&tags(&["greek"])), "onur")?;
                assert_eq!(edited.user_actor_id.as_deref(), Some("onur"));
                assert_eq!(edited.created_by, "bot", "where it came from stays");
                delete(tx, b)?;
                // A deleted memory can't be edited, or deleted again; the
                // transaction goes on.
                assert!(matches!(
                    update(tx, b, "edited after", None, "onur"),
                    Err(crate::StoreError::NotFound(_))
                ));
                assert!(matches!(delete(tx, b), Err(crate::StoreError::NotFound(_))));
                used(tx, &[c])?;
                Ok(())
            })
            .await
            .unwrap();
        let kinds: Vec<&str> = events.iter().map(|e| e.kind.as_str()).collect();
        assert_eq!(kinds, ["memory.updated", "memory.deleted"]);
        let bodies = |found: Vec<Memory>| found.into_iter().map(|m| m.body).collect::<Vec<_>>();
        let (alpha, omega, greek, beta, all, prune) = store
            .read(|c| {
                Ok((
                    search(c, "qa", "alpha", None, 10)?,
                    search(c, "qa", "omega", None, 10)?,
                    search(c, "qa", "greek", None, 10)?,
                    search(c, "qa", "beta", None, 10)?,
                    list(c, "qa", 10)?,
                    least_used(c, "qa", 10)?,
                ))
            })
            .await
            .unwrap();
        assert!(alpha.is_empty(), "the old text is out of the index");
        assert_eq!(bodies(omega), ["omega note"]);
        assert_eq!(bodies(greek), ["omega note"]);
        assert!(beta.is_empty(), "deleted");
        assert_eq!(bodies(all), ["omega note", "gamma note"]);
        assert_eq!(bodies(prune), ["omega note", "gamma note"], "used last");
        let (recent, kept) = store
            .read(move |c| {
                let kept: String =
                    c.query_row("SELECT body FROM memories WHERE id = ?1", [b], |r| r.get(0))?;
                Ok((search(c, "qa", "note", Some(15), 10)?, kept))
            })
            .await
            .unwrap();
        assert_eq!(bodies(recent), ["omega note"], "written since 15");
        assert_eq!(kept, "beta note", "the deleted one is as it was");
    }

    #[tokio::test]
    async fn a_bot_keeps_at_most_500() {
        let (_dir, store) = store().await;
        let none = Vec::new();
        let (last, _) = store
            .write(10, move |tx| {
                insert_run(tx, "r")?;
                for n in 0..MAX_PER_BOT {
                    let body = format!("note {n}");
                    save(tx, by_bot("qa", &body, &none))?.expect("saved");
                }
                let full = save(tx, by_bot("qa", "one more", &none))?;
                let other = save(tx, by_bot("developer", "mine", &none))?;
                Ok((full, other.is_ok()))
            })
            .await
            .unwrap();
        assert_eq!(last.0, Err(Full));
        assert!(last.1, "per bot");
    }
}
