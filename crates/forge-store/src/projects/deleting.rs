//! Deleting a project (ADR 71): what would go, what's in the way, and the
//! one transaction in which all of it goes.
//!
//! Its rows go, and so do the words that others keep of it: nothing brings
//! them back. A run's row stays without its words, as the day's use and a
//! routine's budget are counted from it; so do a memory's, as its number is
//! never given again, and what the log says of your Git (a snapshot, which
//! run moved a branch), as that isn't Forge's to forget.
//!
//! Its folders on disk, and what SQLite and the older copies of the database
//! still hold, go after it, by the daemon: [`unfinished`] says whose.

use super::{must_exist, must_find};
use crate::{Connection, Result, Tx, cards, json, named};
use forge_core::Slug;
use forge_core::approval::ApprovalStatus;
use forge_core::board::Column;
use forge_core::run::RunStatus;
use forge_core::workflow::WorkflowStatus;
use rusqlite::{OptionalExtension, Row, params};
use serde_json::json;

/// What goes with a project, in numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Contents {
    pub cards: u32,
    /// Those of its cards in Ready or later that aren't done, as its
    /// [`Standing`](super::Standing) counts them.
    pub open: u32,
    /// Its own files that are there (ADR 55).
    pub files: u32,
}

/// Why a project can't be deleted now. A delete stops nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InTheWay {
    /// It's the main one, which there always is.
    Main,
    Workflow {
        number: i64,
        status: WorkflowStatus,
    },
    Run {
        number: i64,
        status: RunStatus,
    },
    /// The work of this card comes in, or its copy isn't put back yet.
    ComesIn {
        card: i64,
    },
    /// This ask waits for your answer.
    Asks {
        id: i64,
    },
    /// Git can't commit what's in this card's copy, which would be lost. The
    /// daemon finds this one, as only it looks at files.
    Uncommitted {
        card: i64,
    },
}

/// Its cards.
const CARDS: &str = "SELECT number FROM cards WHERE project = ?1";

/// Its chat and its cards, as messages name them.
const PLACES: &str = "SELECT ?1 UNION ALL SELECT '#' || number FROM cards WHERE project = ?1";

/// Which runs, or workflow runs, are its: those on its cards or in its
/// chat, and those that were for it, but for one on a card that has moved
/// to another project since.
fn its_work() -> String {
    format!(
        "(card IN ({CARDS}) OR channel IN ({PLACES}) OR project = ?1 AND NOT EXISTS
             (SELECT 1 FROM cards AS elsewhere WHERE elsewhere.project <> ?1
                 AND (elsewhere.number = card OR '#' || elsewhere.number = channel)))"
    )
}

/// Which asks are about it: those of its runs or asked in its places, and
/// those that name it or one of its cards, wherever they're asked.
fn its_asks() -> String {
    let work = its_work();
    format!(
        "(run_id IN (SELECT id FROM runs WHERE {work})
             OR workflow_run_id IN (SELECT id FROM workflow_runs WHERE {work})
             OR channel IN ({PLACES})
             OR EXISTS (SELECT 1 FROM json_tree(approvals.payload) AS said
                 WHERE said.key IN ('project', 'channel') AND said.atom IN ({PLACES})
                     OR said.key = 'card' AND said.atom IN ({CARDS})))"
    )
}

/// Which asks would put another project's card into it (`MoveAsk::into`).
/// They're in the way while they're open, but the card's own once answered.
const MOVES_A_CARD_HERE: &str = "payload ->> '$.moving.into' = ?1";

/// What deleting the project `name` would take.
pub fn contents(conn: &Connection, name: &Slug) -> Result<Contents> {
    must_exist(conn, name.as_str())?;
    let sql = "SELECT (SELECT COUNT(*) FROM cards WHERE project = ?1),
             (SELECT COUNT(*) FROM cards WHERE project = ?1 AND column_key NOT IN (?2, ?3)),
             (SELECT COUNT(*) FROM project_files WHERE project = ?1 AND removed_at IS NULL)";
    let of = params![
        name.as_str(),
        Column::Backlog.as_str(),
        Column::Done.as_str()
    ];
    let row = |r: &Row<'_>| {
        Ok(Contents {
            cards: r.get(0)?,
            open: r.get(1)?,
            files: r.get(2)?,
        })
    };
    Ok(conn.query_row(sql, of, row)?)
}

/// What keeps the project `name` from being deleted now, if anything does.
pub fn in_the_way(conn: &Connection, name: &Slug) -> Result<Option<InTheWay>> {
    if must_find(conn, name)?.main {
        return Ok(Some(InTheWay::Main));
    }
    // A workflow run before its steps' runs, which end with it.
    let over = WorkflowStatus::ALL.iter().filter(|s| s.is_over());
    let over = over.map(|s| s.as_str()).collect::<Vec<_>>();
    let workflow = goes_on(conn, "workflow_runs", name, &over, |r| {
        Ok(InTheWay::Workflow {
            number: r.get(0)?,
            status: named(r, 1, "workflow status", WorkflowStatus::parse)?,
        })
    })?;
    if workflow.is_some() {
        return Ok(workflow);
    }
    let over = RunStatus::ALL.iter().filter(|s| s.is_terminal());
    let over = over.map(|s| s.as_str()).collect::<Vec<_>>();
    let run = goes_on(conn, "runs", name, &over, |r| {
        Ok(InTheWay::Run {
            number: r.get(0)?,
            status: named(r, 1, "run status", RunStatus::parse)?,
        })
    })?;
    if run.is_some() {
        return Ok(run);
    }
    let sql = format!(
        "SELECT card FROM card_arrivals
         WHERE card IN ({CARDS}) AND (turn IS NOT NULL OR unclean = 1) ORDER BY card LIMIT 1"
    );
    let comes_in = |r: &Row<'_>| Ok(InTheWay::ComesIn { card: r.get(0)? });
    let coming = conn.query_row(&sql, [name.as_str()], comes_in).optional()?;
    if coming.is_some() {
        return Ok(coming);
    }
    let sql = format!(
        "SELECT id FROM approvals
         WHERE status = ?2 AND ({} OR {MOVES_A_CARD_HERE}) ORDER BY id LIMIT 1",
        its_asks()
    );
    let of = params![name.as_str(), ApprovalStatus::Pending.as_str()];
    let asks = |r: &Row<'_>| Ok(InTheWay::Asks { id: r.get(0)? });
    Ok(conn.query_row(&sql, of, asks).optional()?)
}

/// The oldest of its rows in `table` whose status isn't one of `over`.
fn goes_on(
    conn: &Connection,
    table: &str,
    name: &Slug,
    over: &[&str],
    row: impl FnOnce(&Row<'_>) -> rusqlite::Result<InTheWay>,
) -> Result<Option<InTheWay>> {
    let sql = format!(
        "SELECT number, status FROM {table}
         WHERE status NOT IN (SELECT value FROM json_each(?2)) AND {}
         ORDER BY number LIMIT 1",
        its_work()
    );
    let of = params![name.as_str(), json!(over).to_string()];
    Ok(conn.query_row(&sql, of, row).optional()?)
}

/// Delete the project `name` with all that's its, announced as
/// `project.deleted`, unless something is in the way, which changes nothing.
/// What went, in numbers.
pub fn delete(tx: &mut Tx<'_>, name: &Slug) -> Result<Result<Contents, InTheWay>> {
    if let Some(why) = in_the_way(tx.conn(), name)? {
        return Ok(Err(why));
    }
    let contents = contents(tx.conn(), name)?;
    let numbers = card_numbers(tx.conn(), name)?;
    cards::wait_no_more(tx, &numbers)?;
    pick(tx.conn(), name)?;
    tx.conn().execute_batch(LEAVE_FOLDERS)?;
    tx.conn().execute(FORGET, [tx.now_ms()])?;
    tx.conn().execute_batch(ERASE)?;
    tx.event("project.deleted", "factory", json!({ "project": name }))?;
    Ok(Ok(contents))
}

fn card_numbers(conn: &Connection, name: &Slug) -> Result<Vec<i64>> {
    let mut st = conn.prepare(CARDS)?;
    let numbers = st.query_map([name.as_str()], |r| r.get(0))?;
    Ok(numbers.collect::<rusqlite::Result<_>>()?)
}

/// Write down which rows are the project's, before the first of them goes:
/// what's whose is told by the others.
fn pick(conn: &Connection, name: &Slug) -> Result<()> {
    conn.execute_batch(
        "CREATE TEMP TABLE gone_places (name TEXT PRIMARY KEY);
         CREATE TEMP TABLE gone_cards (number INTEGER PRIMARY KEY);
         CREATE TEMP TABLE gone_runs (id TEXT PRIMARY KEY, number INTEGER);
         CREATE TEMP TABLE gone_workflows (id TEXT PRIMARY KEY, number INTEGER);
         CREATE TEMP TABLE gone_asks (id INTEGER PRIMARY KEY);
         CREATE TEMP TABLE gone_notes (id INTEGER PRIMARY KEY);
         CREATE TEMP TABLE gone_memories (id INTEGER PRIMARY KEY);
         CREATE TEMP TABLE gone_files (number INTEGER PRIMARY KEY);",
    )?;
    let (work, asks) = (its_work(), its_asks());
    for (table, which) in [
        ("gone_places", PLACES),
        ("gone_cards", CARDS),
        (
            "gone_runs",
            &format!("SELECT id, number FROM runs WHERE {work}"),
        ),
        (
            "gone_workflows",
            &format!("SELECT id, number FROM workflow_runs WHERE {work}"),
        ),
        (
            "gone_asks",
            &format!("SELECT id FROM approvals WHERE {asks}"),
        ),
        (
            "gone_notes",
            &format!(
                "SELECT id FROM notes
                 WHERE origin_run_id IN (SELECT id FROM runs WHERE {work})"
            ),
        ),
        (
            "gone_memories",
            "SELECT id FROM memories WHERE project = ?1",
        ),
        (
            "gone_files",
            "SELECT number FROM project_files WHERE project = ?1",
        ),
    ] {
        conn.execute(
            &format!("INSERT INTO temp.{table} {which}"),
            [name.as_str()],
        )?;
    }
    Ok(())
}

/// What's named after a run, a workflow run or a card in Forge's folders is
/// the daemon's to remove.
const LEAVE_FOLDERS: &str = "
    INSERT INTO deletes_unfinished (folders)
        SELECT json_group_array(name) FROM (
            SELECT id AS name FROM gone_runs
            UNION ALL SELECT id FROM gone_workflows
            UNION ALL SELECT 'card-' || number FROM gone_cards);
";

/// Its memories are as those that went 30 days ago (`memories::gone`): a
/// number, and whose bot's it was.
const FORGET: &str = "
    UPDATE memories SET body = '', tags = '', why = NULL, gone_why = NULL, project = NULL,
            deleted_at = COALESCE(deleted_at, ?1), gone = COALESCE(gone, 'deleted')
        WHERE id IN (SELECT id FROM gone_memories)
";

/// Each table after those that name its rows. The search index is made
/// anew: an entry that's deleted leaves its words there until it's merged.
const ERASE: &str = "
    INSERT INTO memories_fts(memories_fts) VALUES ('rebuild');

    DELETE FROM permission_decisions
        WHERE run_id IN (SELECT id FROM gone_runs) OR approval_id IN (SELECT id FROM gone_asks);
    DELETE FROM proposals WHERE approval_id IN (SELECT id FROM gone_asks);
    DELETE FROM report_items
        WHERE card IN (SELECT number FROM gone_cards)
            OR source IN (SELECT name FROM gone_places
                UNION ALL SELECT 'run:' || id FROM gone_runs
                UNION ALL SELECT 'workflow:' || id FROM gone_workflows
                UNION ALL SELECT 'approval:' || id FROM gone_asks)
            OR batch IN (SELECT id FROM report_batches
                WHERE place IN (SELECT name FROM gone_places));
    DELETE FROM report_batches WHERE place IN (SELECT name FROM gone_places);
    DELETE FROM approvals WHERE id IN (SELECT id FROM gone_asks);
    DELETE FROM notes WHERE id IN (SELECT id FROM gone_notes);

    DELETE FROM run_messages WHERE run_id IN (SELECT id FROM gone_runs);
    DELETE FROM run_steps WHERE run_id IN (SELECT id FROM gone_runs);
    DELETE FROM run_grants WHERE run_id IN (SELECT id FROM gone_runs);
    DELETE FROM file_changes WHERE run_id IN (SELECT id FROM gone_runs);
    UPDATE runs SET error = NULL, taint_sources = '[]', workspace_path = NULL, session = NULL
        WHERE id IN (SELECT id FROM gone_runs);
    UPDATE workflow_steps SET outputs = NULL, error = NULL
        WHERE workflow_run_id IN (SELECT id FROM gone_workflows);
    UPDATE workflow_runs SET inputs = '{}', error = NULL, worktree_path = NULL, branch = NULL
        WHERE id IN (SELECT id FROM gone_workflows);

    DELETE FROM project_files WHERE number IN (SELECT number FROM gone_files);
    DELETE FROM card_copies WHERE card IN (SELECT number FROM gone_cards);
    DELETE FROM card_checkouts WHERE card IN (SELECT number FROM gone_cards);
    DELETE FROM card_arrivals WHERE card IN (SELECT number FROM gone_cards);
    DELETE FROM cards_held WHERE card IN (SELECT number FROM gone_cards);
    DELETE FROM report_cards WHERE card IN (SELECT number FROM gone_cards);
    DELETE FROM finished_cards WHERE card IN (SELECT number FROM gone_cards);
    DELETE FROM results WHERE card IN (SELECT number FROM gone_cards);
    DELETE FROM cards WHERE number IN (SELECT number FROM gone_cards);
    DELETE FROM messages WHERE channel IN (SELECT name FROM gone_places);
    DELETE FROM channels WHERE name IN (SELECT name FROM gone_places);
    DELETE FROM projects WHERE name IN (SELECT name FROM gone_places);

    DELETE FROM phone_requests WHERE EXISTS (
        SELECT 1 FROM json_tree(phone_requests.result_json) AS said
        WHERE said.key IN ('project', 'channel')
                AND said.atom IN (SELECT name FROM gone_places)
            OR said.key = 'card' AND said.atom IN (SELECT number FROM gone_cards))
        -- An ask, as the phone that answered it was sent it.
        OR result_json ->> '$.requested_by' IS NOT NULL
            AND result_json ->> '$.id' IN (SELECT id FROM gone_asks);
    DELETE FROM events
        WHERE subject IN (SELECT 'channel:' || name FROM gone_places
                UNION ALL SELECT 'card:' || number FROM gone_cards
                UNION ALL SELECT 'run:' || number FROM gone_runs
                UNION ALL SELECT 'workflow:' || number FROM gone_workflows
                UNION ALL SELECT 'approval:' || id FROM gone_asks
                UNION ALL SELECT 'note:' || id FROM gone_notes
                UNION ALL SELECT 'memory:' || id FROM gone_memories
                UNION ALL SELECT 'file:' || number FROM gone_files)
            OR data ->> '$.channel' IN (SELECT name FROM gone_places)
            OR kind LIKE 'project.%' AND data ->> '$.project' IN (SELECT name FROM gone_places);

    DROP TABLE temp.gone_places;
    DROP TABLE temp.gone_cards;
    DROP TABLE temp.gone_runs;
    DROP TABLE temp.gone_workflows;
    DROP TABLE temp.gone_asks;
    DROP TABLE temp.gone_notes;
    DROP TABLE temp.gone_memories;
    DROP TABLE temp.gone_files;
";

/// A deleted project of which something may still be on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unfinished {
    pub id: i64,
    /// Whether the database's file is rid of it.
    pub erased: bool,
    /// The older copies of the database that may still have it, by name.
    /// Known once it's erased.
    pub copies: Vec<String>,
    /// What its folders in Forge's that may still be there are called: a
    /// run's or a workflow run's id, or `card-80`.
    pub folders: Vec<String>,
}

/// Those there are, the first deleted first.
pub fn unfinished(conn: &Connection) -> Result<Vec<Unfinished>> {
    let sql = "SELECT id, erased, copies, folders FROM deletes_unfinished ORDER BY id";
    let mut st = conn.prepare_cached(sql)?;
    let row = |r: &Row<'_>| {
        Ok(Unfinished {
            id: r.get(0)?,
            erased: r.get(1)?,
            copies: json(r, 2)?,
            folders: json(r, 3)?,
        })
    };
    let rows = st.query_map([], row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The database's file is rid of those that are `ids`, so it isn't written
/// anew for these again, and of its copies only the older ones, `copies`, are
/// still to go for them.
pub fn erased(tx: &mut Tx<'_>, ids: &[i64], copies: &[String]) -> Result<()> {
    tx.conn().execute(
        "UPDATE deletes_unfinished SET erased = 1, copies = ?2
         WHERE id IN (SELECT value FROM json_each(?1))",
        [json!(ids).to_string(), json!(copies).to_string()],
    )?;
    forget_finished(tx)
}

/// The older copies of the database called `names` are gone.
pub fn copies_gone(tx: &mut Tx<'_>, names: &[String]) -> Result<()> {
    tx.conn().execute(
        "UPDATE deletes_unfinished SET copies = (
             SELECT json_group_array(old.value) FROM json_each(deletes_unfinished.copies) AS old
             WHERE old.value NOT IN (SELECT value FROM json_each(?1)))",
        [json!(names).to_string()],
    )?;
    forget_finished(tx)
}

/// The folders of the one that's `id` are gone.
pub fn folders_gone(tx: &mut Tx<'_>, id: i64) -> Result<()> {
    tx.conn().execute(
        "UPDATE deletes_unfinished SET folders = '[]' WHERE id = ?1",
        [id],
    )?;
    forget_finished(tx)
}

/// One of which nothing is left needn't be known any more.
fn forget_finished(tx: &mut Tx<'_>) -> Result<()> {
    tx.conn().execute(
        "DELETE FROM deletes_unfinished WHERE erased = 1 AND copies = '[]' AND folders = '[]'",
        [],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests;
