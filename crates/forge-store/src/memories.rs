//! Memories (spec §5.3, Appendix A `memories`): a bot's private notes,
//! found by full-text search over their text and tags (`memories_fts`).
//!
//! Each records the run that saved it, that run's project, and whether it
//! had read untrusted text by then (`tainted`, shown as `!`). A deleted memory is
//! kept out of every list and search. Texts are checked before they come
//! here (`forge_core::memory::checked`).

use crate::{Result, Tx};
use forge_core::memory::MAX_PER_BOT;
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde_json::json;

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
    /// The project of that run; `None` for yours and for one saved before
    /// this was kept.
    pub project: Option<String>,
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
    /// The run saving it, whose taint it takes (spec §16.1); `None` when
    /// you write it.
    pub run_id: Option<&'a str>,
    /// Who of you writes it: your handle, or `you`; `None` for a bot.
    pub you: Option<&'a str>,
}

/// The bot keeps [`MAX_PER_BOT`] memories already.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Full;

const COLUMNS: &str = "m.id, m.bot_id, m.body, m.tags, m.source_run_id, r.number, m.tainted, \
     m.created_by, m.user_actor_id, m.created_at, m.updated_at, m.last_used_at, m.use_count, \
     m.project";
const FROM: &str = "memories m LEFT JOIN runs r ON r.id = m.source_run_id";

fn from_row(r: &Row<'_>) -> rusqlite::Result<Memory> {
    let tags: String = r.get(3)?;
    Ok(Memory {
        id: r.get(0)?,
        bot: r.get(1)?,
        body: r.get(2)?,
        tags: tags.split_whitespace().map(String::from).collect(),
        source_run_id: r.get(4)?,
        run: r.get(5)?,
        tainted: r.get(6)?,
        created_by: r.get(7)?,
        user_actor_id: r.get(8)?,
        created_at_ms: r.get(9)?,
        updated_at_ms: r.get(10)?,
        last_used_at_ms: r.get(11)?,
        use_count: r.get(12)?,
        project: r.get(13)?,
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
    let tainted = match new.run_id {
        Some(run) => crate::runs::tainted(tx.conn(), run)?,
        None => false,
    };
    let now = tx.now_ms();
    tx.conn().execute(
        "INSERT INTO memories (bot_id, user_actor_id, body, tags, source_run_id, tainted,
             created_by, created_at, updated_at, project)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8,
             (SELECT project FROM runs WHERE id = ?5))",
        params![
            new.bot,
            new.you,
            new.body,
            new.tags.join(" "),
            new.run_id,
            tainted,
            if new.run_id.is_some() { "bot" } else { "you" },
            now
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
            run_id: Some("r"),
            you: None,
        }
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
        assert!(mine[0].project.is_some(), "and that run's project");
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
