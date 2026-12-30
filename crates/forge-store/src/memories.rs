//! Memories (spec §5.3, Appendix A `memories`): a bot's private notes.
//! [`matching`] finds them by their words, and [`gone`] has what became of
//! those that are replaced, dropped or deleted.
//!
//! Each records whose it is ([`Whose`]), the run that saved it, and whether
//! that had read untrusted text by then (`tainted`, shown as `!`). What a
//! marked run may do to a memory, and that a mark stays, is decided here
//! ([`Refused`], ADR 67). Texts are checked before they come here
//! (`forge_core::memory::checked`), and so is whether you told a run what it
//! saves for every project.

pub mod gone;
pub mod matching;

use crate::{Result, Tx, named};
use forge_core::memory::MAX_PER_BOT;
use gone::{Going, Gone, How};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde_json::json;

/// Which projects a memory is for (ADR 67).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Whose {
    /// The one of the run that saved it, or of the one it took the place of.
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
    /// What it was learned from, in its bot's words; `None` for yours, and
    /// for one from before reasons were kept.
    pub why: Option<String>,
    /// The run that saved it, by id and number, and that one's card; `None`
    /// if you wrote it.
    pub source_run_id: Option<String>,
    pub run: Option<i64>,
    pub card: Option<i64>,
    pub whose: Whose,
    pub tainted: bool,
    /// The one it took the place of.
    pub replaces: Option<i64>,
    /// One of another project that says the same, as its bot said.
    pub same_as: Option<i64>,
    /// `bot` or `you`.
    pub created_by: String,
    /// Who of you last wrote it, if you did: your handle, or `you`.
    pub user_actor_id: Option<String>,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
    pub last_used_at_ms: Option<i64>,
    pub use_count: i64,
    pub gone: Option<Gone>,
}

/// A memory to save.
#[derive(Debug, Clone, Copy)]
pub struct NewMemory<'a> {
    pub bot: &'a str,
    pub body: &'a str,
    pub tags: &'a [String],
    pub why: Option<&'a str>,
    pub by: By<'a>,
    pub beside: Option<Beside>,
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
    /// The project the run is in; or, if it takes the place of another
    /// project's, that one.
    ItsProject,
    EveryProject,
}

/// What a new memory is to another of its bot's, by its number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Beside {
    /// It takes its place, and its mark.
    Replaces(i64),
    /// It says the same.
    SameAs(i64),
}

/// Why a memory isn't saved or dropped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// The bot has none of that number, or it's gone.
    Missing,
    /// The run is marked, and the memory it would replace or drop isn't.
    Unmarked,
    /// A project's would take a general one's place.
    General,
    /// It would be marked, and for every project.
    Marked,
    /// The bot keeps [`MAX_PER_BOT`], and none may go for this one: it's
    /// marked, and they aren't.
    Full,
}

const COLUMNS: &str = "m.id, m.bot_id, m.body, m.tags, m.source_run_id, r.number, m.tainted, \
     m.created_by, m.user_actor_id, m.created_at, m.updated_at, m.last_used_at, m.use_count, \
     m.project, m.general, m.why, r.card, m.replaces, m.same_as, m.deleted_at, m.gone, \
     m.gone_why, g.number, g.card, (SELECT n.id FROM memories n WHERE n.replaces = m.id)";
const FROM: &str = "memories m LEFT JOIN runs r ON r.id = m.source_run_id \
     LEFT JOIN runs g ON g.id = m.gone_run_id";
/// Never used first, then the fewest uses, then the longest unused.
const LEAST_USED: &str = "m.use_count, COALESCE(m.last_used_at, m.created_at), m.id";

fn from_row(r: &Row<'_>) -> rusqlite::Result<Memory> {
    let tags: String = r.get(3)?;
    let whose = match (r.get(14)?, r.get(13)?) {
        (true, _) => Whose::EveryProject,
        (false, Some(project)) => Whose::Project(project),
        (false, None) => Whose::NotKnown,
    };
    let gone = match r.get(19)? {
        Some(at_ms) => Some(Gone {
            at_ms,
            how: named(r, 20, "way a memory went", How::parse)?,
            why: r.get(21)?,
            run: r.get(22)?,
            card: r.get(23)?,
            replaced_by: r.get(24)?,
        }),
        None => None,
    };
    Ok(Memory {
        id: r.get(0)?,
        bot: r.get(1)?,
        body: r.get(2)?,
        tags: tags.split_whitespace().map(String::from).collect(),
        why: r.get(15)?,
        source_run_id: r.get(4)?,
        run: r.get(5)?,
        card: r.get(16)?,
        whose,
        tainted: r.get(6)?,
        replaces: r.get(17)?,
        same_as: r.get(18)?,
        created_by: r.get(7)?,
        user_actor_id: r.get(8)?,
        created_at_ms: r.get(9)?,
        updated_at_ms: r.get(10)?,
        last_used_at_ms: r.get(11)?,
        use_count: r.get(12)?,
        gone,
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

/// Whether a run may replace or drop `memory`: a marked run changes nothing
/// that isn't marked too.
fn may_touch(marked_run: bool, memory: &Memory) -> bool {
    !marked_run || memory.tainted
}

/// Save a memory; announced as `memory.saved`. The one it takes the place of
/// goes, or the least used if its bot keeps [`MAX_PER_BOT`] already. A
/// refused one changes nothing.
pub fn save(tx: &mut Tx<'_>, new: NewMemory<'_>) -> Result<Result<Memory, Refused>> {
    let (run, you, created_by, kept_for) = match new.by {
        By::Run(run, kept_for) => (Some(run), None, "bot", kept_for),
        By::You(you) => (None, Some(you), "you", For::EveryProject),
    };
    let marked_run = match run {
        Some(run) => crate::runs::tainted(tx.conn(), run)?,
        None => false,
    };
    let (replaces, same_as) = match new.beside {
        Some(Beside::Replaces(id)) => (Some(id), None),
        Some(Beside::SameAs(id)) => (None, Some(id)),
        None => (None, None),
    };
    if let Some(id) = same_as
        && current(tx.conn(), new.bot, id)?.is_none()
    {
        return Ok(Err(Refused::Missing));
    }
    let old = match replaces {
        Some(id) => match current(tx.conn(), new.bot, id)? {
            Some(old) => Some(old),
            None => return Ok(Err(Refused::Missing)),
        },
        None => None,
    };
    if let Some(old) = &old {
        if !may_touch(marked_run, old) {
            return Ok(Err(Refused::Unmarked));
        }
        if old.whose == Whose::EveryProject && kept_for == For::ItsProject {
            return Ok(Err(Refused::General));
        }
    }
    let tainted = marked_run || old.as_ref().is_some_and(|old| old.tainted);
    if tainted && kept_for == For::EveryProject {
        return Ok(Err(Refused::Marked));
    }
    if let Some(old) = &old {
        let replaced = Going {
            how: How::Replaced,
            run,
            why: None,
        };
        gone::go(tx, old, replaced)?;
    } else if count(tx.conn(), new.bot)? >= MAX_PER_BOT
        && !gone::make_room(tx, new.bot, tainted, run)?
    {
        return Ok(Err(Refused::Full));
    }
    let its_project = old.as_ref().and_then(|old| match &old.whose {
        Whose::Project(project) => Some(project),
        Whose::EveryProject | Whose::NotKnown => None,
    });
    tx.conn().execute(
        "INSERT INTO memories (bot_id, user_actor_id, body, tags, source_run_id, tainted,
             created_by, created_at, updated_at, general, why, replaces, same_as, project)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8, ?9, ?10, ?11, ?12,
             CASE WHEN ?9 THEN NULL
                  ELSE COALESCE(?13, (SELECT project FROM runs WHERE id = ?5)) END)",
        params![
            new.bot,
            you,
            new.body,
            new.tags.join(" "),
            run,
            tainted,
            created_by,
            tx.now_ms(),
            kept_for == For::EveryProject,
            new.why,
            replaces,
            same_as,
            its_project,
        ],
    )?;
    let id = tx.conn().last_insert_rowid();
    let saved = must_get(tx.conn(), id)?;
    tx.event("memory.saved", &subject(id), event_data(&saved))?;
    Ok(Ok(saved))
}

/// A memory that isn't gone.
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

/// `bot`'s memory `id`, gone or not, while its words are kept.
pub fn of_bot(conn: &Connection, bot: &str, id: i64) -> Result<Option<Memory>> {
    Ok(conn
        .query_row(
            &format!(
                "SELECT {COLUMNS} FROM {FROM} WHERE m.id = ?1 AND m.bot_id = ?2 AND m.body != ''"
            ),
            params![id, bot],
            from_row,
        )
        .optional()?)
}

/// `bot`'s memory `id`, unless it's gone.
pub fn current(conn: &Connection, bot: &str, id: i64) -> Result<Option<Memory>> {
    Ok(of_bot(conn, bot, id)?.filter(|m| m.gone.is_none()))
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

/// `bot`'s memories, the least used first: the order they make room in.
pub fn least_used(conn: &Connection, bot: &str, limit: u32) -> Result<Vec<Memory>> {
    query(
        conn,
        &format!(
            "SELECT {COLUMNS} FROM {FROM} WHERE m.bot_id = ?1 AND m.deleted_at IS NULL
             ORDER BY {LEAST_USED} LIMIT ?2"
        ),
        params![bot, limit],
    )
}

fn query(conn: &Connection, sql: &str, params: impl rusqlite::Params) -> Result<Vec<Memory>> {
    let mut st = conn.prepare_cached(sql)?;
    let rows = st.query_map(params, from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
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

/// The memories that fitted what a run was asked: each used once more, now.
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
    use super::gone::delete;
    use super::matching::search;
    use super::*;
    use crate::testing::{insert_run, store};

    pub(super) fn tags(t: &[&str]) -> Vec<String> {
        t.iter().map(|s| (*s).to_string()).collect()
    }

    pub(super) fn by_bot<'a>(bot: &'a str, body: &'a str, tags: &'a [String]) -> NewMemory<'a> {
        NewMemory {
            bot,
            body,
            tags,
            why: Some("it was so"),
            by: By::Run("r", For::ItsProject),
            beside: None,
        }
    }

    /// Saves for qa what it learned in a run of `project`, a new one each time.
    pub(super) fn learned(tx: &mut Tx<'_>, project: &str, body: &str) -> Result<i64> {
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
    pub(super) fn told(tx: &mut Tx<'_>, body: &str) -> Result<i64> {
        let new = NewMemory {
            by: By::You("onur"),
            ..by_bot("qa", body, &[])
        };
        Ok(save(tx, new)?.expect("room").id)
    }

    /// Sets columns of a memory as `change` says.
    pub(super) fn change(tx: &Tx<'_>, id: i64, change: &str) -> Result<()> {
        let sql = format!("UPDATE memories SET {change} WHERE id = ?1");
        tx.conn().execute(&sql, [id])?;
        Ok(())
    }

    #[tokio::test]
    async fn a_memory_says_what_it_was_learned_from() {
        let (_dir, store) = store().await;
        let kept = store.write(10, |tx| {
            insert_run(tx, "r")?;
            let saved = save(tx, by_bot("qa", "Seed it.", &tags(&["db"])))?.expect("saved");
            assert_eq!(saved.why.as_deref(), Some("it was so"));
            assert_eq!((saved.run, saved.card), (Some(1), None));
            assert_eq!(saved.created_by, "bot");
            assert_eq!(saved.whose, Whose::Project("shop".into()), "its run's");
            Ok(())
        });
        kept.await.unwrap();
    }

    #[tokio::test]
    async fn an_edit_is_searched_a_deleted_one_is_gone_and_use_orders_whats_least_used() {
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
        let (alpha, omega, greek, beta, all, least) = store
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
        assert_eq!(bodies(least), ["omega note", "gamma note"], "used last");
        let recent = store.read(|c| search(c, "qa", "note", Some(15), 10));
        assert_eq!(
            bodies(recent.await.unwrap()),
            ["omega note"],
            "written since 15"
        );
    }

    /// Runs of the project `shop`: `r`, clean, and `m`, marked.
    fn two_runs(tx: &mut Tx<'_>) -> Result<()> {
        insert_run(tx, "r")?;
        insert_run(tx, "m")?;
        crate::runs::taint(tx, "m", "a page")
    }

    fn instead_of<'a>(id: i64, run: &'a str, kept_for: For) -> NewMemory<'a> {
        NewMemory {
            by: By::Run(run, kept_for),
            beside: Some(Beside::Replaces(id)),
            ..by_bot("qa", "The newer.", &[])
        }
    }

    #[tokio::test]
    async fn one_that_replaces_another_is_new_links_to_it_and_is_for_the_same_project() {
        let (_dir, store) = store().await;
        let ((), events) = store
            .write(10, |tx| {
                two_runs(tx)?;
                let old = learned(tx, "web", "The older.")?;
                let new = save(tx, instead_of(old, "r", For::ItsProject))?.expect("saved");
                assert_eq!(new.replaces, Some(old));
                assert_eq!(new.whose, Whose::Project("web".into()), "not its run's");
                let gone = of_bot(tx.conn(), "qa", old)?.expect("read").gone;
                let gone = gone.expect("gone");
                assert_eq!((gone.how, gone.replaced_by), (How::Replaced, Some(new.id)));
                assert_eq!(gone.run, Some(1));
                let again = save(tx, instead_of(old, "r", For::ItsProject))?;
                assert_eq!(again, Err(Refused::Missing), "it's gone");

                // One whose project isn't known is its run's from here on.
                let older = learned(tx, "web", "Before.")?;
                change(tx, older, "project = NULL")?;
                let new = save(tx, instead_of(older, "r", For::ItsProject))?.expect("saved");
                assert_eq!(new.whose, Whose::Project("shop".into()));
                Ok(())
            })
            .await
            .unwrap();
        let kinds: Vec<_> = events.iter().map(|e| e.kind.as_str()).collect();
        assert_eq!(kinds.iter().filter(|k| **k == "memory.deleted").count(), 2);
    }

    #[tokio::test]
    async fn a_projects_memory_never_replaces_a_general_one() {
        let (_dir, store) = store().await;
        let tried = store.write(10, |tx| {
            two_runs(tx)?;
            let general = told(tx, "Say what you ran.")?;
            let refused = save(tx, instead_of(general, "r", For::ItsProject))?;
            assert_eq!(refused, Err(Refused::General));
            assert!(get(tx.conn(), general)?.is_some(), "it stands");
            let new = save(tx, instead_of(general, "r", For::EveryProject))?.expect("saved");
            assert_eq!(new.whose, Whose::EveryProject);
            Ok(())
        });
        tried.await.unwrap();
    }

    /// ADR 67, point 18: whichever run saves it.
    #[tokio::test]
    async fn one_that_replaces_a_marked_one_is_marked() {
        let (_dir, store) = store().await;
        let tried = store.write(10, |tx| {
            two_runs(tx)?;
            for run in ["r", "m"] {
                let old = learned(tx, "shop", &format!("from a page, for {run}"))?;
                change(tx, old, "tainted = 1")?;
                let new = save(tx, instead_of(old, run, For::ItsProject))?.expect("saved");
                assert!(new.tainted, "{run}");
            }
            Ok(())
        });
        tried.await.unwrap();
    }

    /// ADR 67, point 18: not by you either, whose words come in a clean run.
    #[tokio::test]
    async fn a_marked_one_never_becomes_general() {
        let (_dir, store) = store().await;
        let tried = store.write(10, |tx| {
            two_runs(tx)?;
            let marked = learned(tx, "shop", "From a page.")?;
            change(tx, marked, "tainted = 1")?;
            for run in ["r", "m"] {
                let refused = save(tx, instead_of(marked, run, For::EveryProject))?;
                assert_eq!(refused, Err(Refused::Marked), "{run}");
            }
            let new = NewMemory {
                by: By::Run("m", For::EveryProject),
                ..by_bot("qa", "From another page.", &[])
            };
            assert_eq!(save(tx, new)?, Err(Refused::Marked));
            assert!(get(tx.conn(), marked)?.is_some(), "it stands");
            Ok(())
        });
        tried.await.unwrap();
    }

    /// ADR 67, point 18: it saves its own beside it.
    #[tokio::test]
    async fn a_marked_run_replaces_no_unmarked_one() {
        let (_dir, store) = store().await;
        let tried = store.write(10, |tx| {
            two_runs(tx)?;
            let clean = learned(tx, "shop", "Mine.")?;
            let refused = save(tx, instead_of(clean, "m", For::ItsProject))?;
            assert_eq!(refused, Err(Refused::Unmarked));
            assert!(get(tx.conn(), clean)?.is_some(), "it stands");
            let beside = NewMemory {
                beside: None,
                ..instead_of(clean, "m", For::ItsProject)
            };
            assert!(save(tx, beside)?.expect("saved").tainted);
            Ok(())
        });
        tried.await.unwrap();
    }

    #[tokio::test]
    async fn a_bot_names_only_memories_of_its_own() {
        let (_dir, store) = store().await;
        let tried = store.write(10, |tx| {
            two_runs(tx)?;
            let qas = learned(tx, "shop", "Mine.")?;
            for beside in [Beside::Replaces(qas), Beside::SameAs(qas)] {
                let new = NewMemory {
                    beside: Some(beside),
                    ..by_bot("developer", "Not yours.", &[])
                };
                assert_eq!(save(tx, new)?, Err(Refused::Missing), "{beside:?}");
            }
            let same = NewMemory {
                beside: Some(Beside::SameAs(qas)),
                ..by_bot("qa", "The same.", &[])
            };
            assert_eq!(save(tx, same)?.expect("saved").same_as, Some(qas));
            assert!(get(tx.conn(), qas)?.is_some(), "both stand");
            Ok(())
        });
        tried.await.unwrap();
    }
}
