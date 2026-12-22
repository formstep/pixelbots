//! A card in Ready and what it starts (spec §10.1, §16.1): what it waits
//! for, whether it starts now, which cards a change starts, and who wrote
//! the title and description its run is given.
//!
//! Changing a card is the parent module's; starting a run is the daemon's.

use super::{COLUMNS, Card, found, from_row, get, move_to, subject};
use crate::{Result, StoreError, Tx, runs, workflow_runs};
use forge_core::Slug;
use forge_core::board::{self, Column, Who};
use rusqlite::Connection;
use serde_json::json;

/// The cards a card waits for that aren't done yet, in the order named.
pub fn waiting_for(conn: &Connection, card: &Card) -> Result<Vec<i64>> {
    let mut waiting = Vec::new();
    for &other in &card.blocked_by {
        if !get(conn, other)?.is_some_and(|c| c.column == Column::Done) {
            waiting.push(other);
        }
    }
    Ok(waiting)
}

/// The cards in Ready that wait for `number`, oldest first.
fn waiting_on(conn: &Connection, number: i64) -> Result<Vec<Card>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLUMNS} FROM cards WHERE column_key = ?1 ORDER BY number"
    ))?;
    let ready = stmt
        .query_map([Column::Ready.as_str()], from_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(ready
        .into_iter()
        .filter(|c| c.blocked_by.contains(&number))
        .collect())
}

/// What a card started that is still going, if anything: its newest run,
/// or its newest workflow run.
fn going(conn: &Connection, card: &Card) -> Result<Option<String>> {
    let runs = runs::of_card(conn, card.number)?;
    if let Some(run) = runs.last().filter(|r| !r.status.is_terminal()) {
        return Ok(Some(format!("its run #{} is still going", run.number)));
    }
    let workflows = workflow_runs::of_card(conn, card.number)?;
    let going = workflows.last().filter(|w| !w.status.is_over());
    Ok(going.map(|w| format!("its workflow run #{} is still going", w.number)))
}

/// The bot a card starts now (spec §10.1), if any.
///
/// It's in Ready, a bot is responsible for it, every card it waits for is
/// done, and nothing it started (a run, a workflow run) is still going, so
/// moving it back and forth never starts a second one beside it.
pub fn starts(conn: &Connection, card: &Card) -> Result<Option<Slug>> {
    if going(conn, card)?.is_some() {
        return Ok(None);
    }
    let done = waiting_for(conn, card)?.is_empty();
    Ok(board::starts(card.column, card.assignee.as_ref(), done).cloned())
}

/// Why a run of `card`'s bot can't be the card's own run now, if it can't.
///
/// That's a run you start with a message naming the card (spec §6.2). It
/// can't when the card is done, something it started is still going, or
/// it waits for a card that isn't done: the rules a card in Ready starts
/// by, in any column but Done, since you naming it is moving it on.
pub fn not_workable(conn: &Connection, card: &Card) -> Result<Option<String>> {
    if card.column == Column::Done {
        return Ok(Some("it's done".into()));
    }
    if let Some(why) = going(conn, card)? {
        return Ok(Some(why));
    }
    if let Some(first) = waiting_for(conn, card)?.first() {
        return Ok(Some(format!("it waits for #{first}")));
    }
    Ok(None)
}

/// The cards a change to a card starts, each with its bot, oldest first.
///
/// That's the card itself if the change brought it into Ready
/// ([`board::arrives`]), and the cards in Ready waiting for it if it
/// reached Done ([`board::finishes`]); each only if it [`starts`] now.
/// `before` is the card as it was, `None` for a new one.
pub fn starting(
    conn: &Connection,
    before: Option<&Card>,
    after: &Card,
) -> Result<Vec<(Card, Slug)>> {
    let mut candidates = Vec::new();
    if board::arrives(before.map(Card::readiness), after.readiness()) {
        candidates.push(after.clone());
    }
    if board::finishes(before.map(|b| b.column), after.column) {
        candidates.extend(waiting_on(conn, after.number)?);
    }
    let mut starting = Vec::new();
    for card in candidates {
        if let Some(bot) = starts(conn, &card)? {
            starting.push((card, bot));
        }
    }
    Ok(starting)
}

/// What forged started for a card in Ready.
#[derive(Debug, Clone, Copy)]
pub enum Started<'a> {
    /// Run `number` of `bot`.
    Run { number: i64, bot: &'a Slug },
    /// Workflow run `number` of `workflow`.
    Workflow { number: i64, workflow: &'a str },
}

/// forged started what works on a card: it moves to In progress, and its
/// activity says what that is.
pub fn started(tx: &mut Tx<'_>, card: &Card, what: Started<'_>) -> Result<Card> {
    let moved = move_to(
        tx,
        card.number,
        card.version,
        Column::InProgress,
        &Who::Forge,
    )?;
    let data = match what {
        Started::Run { number, bot } => json!({
            "number": card.number,
            "run": number,
            "bot": bot.as_str(),
            "by": Who::Forge.to_text(),
        }),
        Started::Workflow { number, workflow } => json!({
            "number": card.number,
            "workflow_run": number,
            "workflow": workflow,
            "by": Who::Forge.to_text(),
        }),
    };
    tx.event("card.started", &subject(card.number), data)?;
    Ok(moved)
}

/// Who wrote a card's title and its description, as far as trusting them
/// goes ([`authors`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Authors {
    pub title: Who,
    pub description: Who,
}

/// Who wrote a card's title and description: the trust of what a card asks
/// for (spec §16.1).
///
/// Read from its events (every change is one). A field a bot wrote stays
/// that bot's (the last bot's) after you edit it: an edit says the field
/// changed, not how much of the bot's text is left.
pub fn authors(conn: &Connection, number: i64) -> Result<Authors> {
    let card = found(conn, number)?;
    let mut authors = Authors {
        title: card.created_by.clone(),
        description: card.created_by,
    };
    let mut stmt = conn.prepare(
        "SELECT data FROM events WHERE subject = ?1 AND kind = 'card.changed' ORDER BY seq",
    )?;
    let rows = stmt.query_map([subject(number)], |r| r.get::<_, String>(0))?;
    for data in rows {
        let data: serde_json::Value = serde_json::from_str(&data?)
            .map_err(|e| StoreError::Corrupt(format!("card #{number}'s change: {e}")))?;
        let by = data["by"]
            .as_str()
            .and_then(Who::parse)
            .ok_or_else(|| StoreError::Corrupt(format!("card #{number}'s change names nobody")))?;
        let changed = |field: &str| {
            data["changed"]
                .as_array()
                .is_some_and(|all| all.iter().any(|f| f == field))
        };
        if changed("title") {
            authors.title = after(&authors.title, &by);
        }
        if changed("description") {
            authors.description = after(&authors.description, &by);
        }
    }
    Ok(authors)
}

/// Who a field counts as written by once `by` changed it: a bot's text
/// stays the bot's until another bot writes it.
fn after(was: &Who, by: &Who) -> Who {
    match (was, by) {
        (Who::Bot(_), Who::You | Who::Forge) => was.clone(),
        _ => by.clone(),
    }
}
