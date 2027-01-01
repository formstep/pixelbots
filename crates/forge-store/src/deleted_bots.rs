//! Deleting a bot (ADR 71): what would go, which of its work is in the way,
//! and the one transaction in which it goes.
//!
//! Its memories go, and its name on open cards and in the projects' lists.
//! What it said and did stays: its messages, runs and finished cards keep its
//! id, and its face stays its own ([`crate::faces`]).
//!
//! Its folder in the factory goes after that, by the daemon: until it has,
//! [`leaving`] names it. Its kept face marks it deleted until a new bot takes
//! its id; no run of it begins meanwhile, even from an old config.

use crate::cards::{self, By, Edit, Set};
use crate::projects::{self, Change};
use crate::{Connection, Result, StoreError, Tx, faces, factory_files, memories, named};
use forge_core::Slug;
use forge_core::approval::ApprovalStatus;
use forge_core::board::{Column, Who};
use forge_core::run::RunStatus;
use forge_core::trust::TrustSource;
use forge_core::workflow::WorkflowStatus;
use rusqlite::{OptionalExtension, params};
use serde_json::json;

/// What goes with a bot, and what goes on without it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Contents {
    /// Those it has now.
    pub memories: usize,
    /// Whether the database holds words of its memories, those that went
    /// lately among them: then older copies of it hold them too.
    pub words: bool,
    /// Its cards that aren't done, which are nobody's after it.
    pub cards: Vec<i64>,
    /// The projects it's in, the oldest first.
    pub projects: Vec<Slug>,
}

/// Which of its work keeps a bot from being deleted. A delete stops nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InTheWay {
    Run {
        number: i64,
        status: RunStatus,
    },
    /// This workflow run still has a step for it.
    WorkflowRun {
        number: i64,
        status: WorkflowStatus,
    },
    /// This ask of its, or about it, waits for your answer.
    Asks {
        id: i64,
    },
}

/// What deleting `bot` would take.
pub fn contents(conn: &Connection, bot: &Slug) -> Result<Contents> {
    let sql = "SELECT EXISTS (SELECT 1 FROM memories WHERE bot_id = ?1 AND body != '')";
    let mut open = conn.prepare(
        "SELECT number FROM cards WHERE assignee = ?1 AND column_key != ?2 ORDER BY number",
    )?;
    let assignee = Who::Bot(bot.clone()).to_text();
    let open = open.query_map([assignee.as_str(), Column::Done.as_str()], |r| r.get(0))?;
    let in_it = projects::all(conn)?;
    let in_it = in_it.iter().filter(|project| project.bots.contains(bot));
    Ok(Contents {
        memories: memories::count(conn, bot.as_str())?,
        words: conn.query_row(sql, [bot.as_str()], |r| r.get(0))?,
        cards: open.collect::<rusqlite::Result<_>>()?,
        projects: in_it.map(|project| project.name.clone()).collect(),
    })
}

/// The first of `bot`'s work that isn't over, if any; its files are in
/// `folder` in the factory.
pub fn in_the_way(conn: &Connection, bot: &Slug, folder: &str) -> Result<Option<InTheWay>> {
    let over = RunStatus::ALL.iter().filter(|s| s.is_terminal());
    let over = json!(over.map(|s| s.as_str()).collect::<Vec<_>>()).to_string();
    let sql = "SELECT number, status FROM runs
         WHERE bot = ?1 AND status NOT IN (SELECT value FROM json_each(?2))
         ORDER BY number LIMIT 1";
    let run = conn.query_row(sql, [bot.as_str(), &over], |r| {
        Ok(InTheWay::Run {
            number: r.get(0)?,
            status: named(r, 1, "run status", RunStatus::parse)?,
        })
    });
    if let Some(run) = run.optional()? {
        return Ok(Some(run));
    }
    // As the workflow was when the run began, which it goes on by.
    let over = WorkflowStatus::ALL.iter().filter(|s| s.is_over());
    let over = json!(over.map(|s| s.as_str()).collect::<Vec<_>>()).to_string();
    let sql = "SELECT w.number, w.status
         FROM workflow_runs w JOIN config_snapshots s ON s.id = w.config_snapshot
         WHERE w.status NOT IN (SELECT value FROM json_each(?2))
             AND EXISTS (SELECT 1 FROM json_tree(s.body, '$.workflows.\"' || w.workflow || '\"')
                 AS said WHERE said.key = 'bot' AND said.atom = ?1)
         ORDER BY w.number LIMIT 1";
    let workflow = conn.query_row(sql, [bot.as_str(), &over], |r| {
        Ok(InTheWay::WorkflowRun {
            number: r.get(0)?,
            status: named(r, 1, "workflow status", WorkflowStatus::parse)?,
        })
    });
    if let Some(workflow) = workflow.optional()? {
        return Ok(Some(workflow));
    }
    // One it asked, or that names it: to start it, to put it in a project, to
    // give it a card or to change its files.
    let sql = "SELECT id FROM approvals
         WHERE status = ?2 AND (requested_by = ?1
             OR run_id IN (SELECT id FROM runs WHERE bot = ?1)
             OR EXISTS (SELECT 1 FROM json_tree(approvals.payload) AS said
                 WHERE said.atom = ?1 AND (said.key IN ('bot', 'by') OR said.path LIKE '%.bots')
                     OR said.atom = 'bot:' || ?1
                     OR said.key IN ('path', 'file')
                         AND substr(said.atom, 1, length(?3) + 1) = ?3 || '/'))
         ORDER BY id LIMIT 1";
    let of = params![bot.as_str(), ApprovalStatus::Pending.as_str(), folder];
    let asks = conn.query_row(sql, of, |r| Ok(InTheWay::Asks { id: r.get(0)? }));
    Ok(asks.optional()?)
}

/// Delete `bot`, whose files are in `folder` in the factory, announced as
/// `bot.deleted`, unless some work of it is in the way, which changes
/// nothing. What went.
///
/// The files that say what it may do are trusted no more from here on; that
/// they're gone is for the daemon to see to, and to say by [`left`].
pub fn delete(tx: &mut Tx<'_>, bot: &Slug, folder: &str) -> Result<Result<Contents, InTheWay>> {
    if let Some(why) = in_the_way(tx.conn(), bot, folder)? {
        return Ok(Err(why));
    }
    let contents = contents(tx.conn(), bot)?;
    if contents.words {
        memories::gone::erase(tx, "bot_id = ?2", bot.as_str())?;
        projects::deleting::erase_later(tx)?;
    }
    for &number in &contents.cards {
        let nobodys = Edit {
            assignee: Some(Set::Clear),
            ..Edit::default()
        };
        if let Some(card) = cards::get(tx.conn(), number)? {
            cards::edit(tx, number, card.version, &nobodys, By::You)?;
        }
    }
    for name in &contents.projects {
        let all = projects::all(tx.conn())?;
        let mut bots = all
            .get(name.as_str())
            .map_or(Vec::new(), |p| p.bots.clone());
        bots.retain(|other| other != bot);
        let without = Change {
            bots: Some(bots),
            ..Change::default()
        };
        projects::change(tx, name, &without)?;
    }
    // Its next run would have been given them, and a new bot's would be.
    tx.conn().execute(
        "UPDATE notes SET status = 'expired' WHERE to_bot = ?1 AND status = 'sent'",
        [bot.as_str()],
    )?;
    let its = format!("{folder}/");
    let trusted = factory_files::all(tx.conn())?.into_keys();
    for path in trusted.filter(|path| path.starts_with(&its)) {
        factory_files::forget(tx, &path, TrustSource::You)?;
    }
    faces::keep(tx, bot.as_str())?;
    tx.conn().execute(
        "INSERT OR REPLACE INTO bots_leaving (bot, folder) VALUES (?1, ?2)",
        [bot.as_str(), folder],
    )?;
    tx.event("bot.deleted", "factory", json!({ "bot": bot }))?;
    Ok(Ok(contents))
}

/// The deleted bots whose files may still be there: each bot's id and its
/// folder in the factory.
pub fn leaving(conn: &Connection) -> Result<Vec<(Slug, String)>> {
    let mut st = conn.prepare("SELECT bot, folder FROM bots_leaving ORDER BY bot")?;
    let rows = st.query_map([], |r| {
        let bot = named(r, 0, "bot", |id| Slug::new(id).ok())?;
        Ok((bot, r.get(1)?))
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// `bot`'s files aren't Forge's to remove any more.
pub fn left(tx: &mut Tx<'_>, bot: &Slug) -> Result<()> {
    tx.conn()
        .execute("DELETE FROM bots_leaving WHERE bot = ?1", [bot.as_str()])?;
    Ok(())
}

/// Refuses work for a deleted bot, which whoever starts it may not know
/// yet. Finishing filesystem cleanup doesn't end this guard: only loading
/// or writing and trusting an actual replacement clears the face's deleted
/// mark (`faces::settle`).
pub(crate) fn must_stay(conn: &Connection, bot: &str) -> Result<()> {
    crate::renamed_bots::must_stay(conn, bot)?;
    let sql = "SELECT EXISTS (SELECT 1 FROM bots_leaving WHERE bot = ?1)
         OR EXISTS (SELECT 1 FROM bot_faces WHERE bot = ?1 AND deleted = 1)";
    if conn.query_row(sql, [bot], |r| r.get(0))? {
        return Err(StoreError::Conflict(format!("the bot `{bot}` is deleted")));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
