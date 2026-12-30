//! A card in Ready and what it starts (spec §10.1, §16.1): what it waits
//! for, whether it starts now, which cards a change starts, and who wrote
//! the title and description its run is given.
//!
//! Changing a card is the parent module's; starting a run is the daemon's.

use super::{By, COLUMNS, Card, found, from_row, get, move_to, subject};
use crate::{Result, StoreError, Tx, approvals, card_arrivals, runs, workflow_runs};
use forge_core::Slug;
use forge_core::board::columns::{Columns, Spot};
use forge_core::board::{self, Column, Who};
use rusqlite::Connection;
use serde_json::json;

/// The cards a card waits for that aren't done yet, in the order named.
pub fn waiting_for(conn: &Connection, card: &Card) -> Result<Vec<i64>> {
    waiting(conn, card, card)
}

/// [`waiting_for`], with the card `changed` as it is there, whatever the
/// store has of it: a change can be looked at before it's written.
fn waiting(conn: &Connection, card: &Card, changed: &Card) -> Result<Vec<i64>> {
    let mut waiting = Vec::new();
    for &other in &card.blocked_by {
        let column = if other == changed.number {
            Some(changed.column)
        } else {
            get(conn, other)?.map(|c| c.column)
        };
        if column != Some(Column::Done) {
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

/// What a card started that is still going, if anything: its newest run, or
/// its newest workflow run, or its work coming in on your yes.
pub fn going(conn: &Connection, card: &Card) -> Result<Option<String>> {
    let runs = runs::of_card(conn, card.number)?;
    if let Some(run) = runs.last().filter(|r| !r.status.is_terminal()) {
        return Ok(Some(format!("its run #{} is still going", run.number)));
    }
    let workflows = workflow_runs::of_card(conn, card.number)?;
    let going = workflows.last().filter(|w| !w.status.is_over());
    if let Some(w) = going {
        return Ok(Some(format!(
            "its workflow run #{} is still going",
            w.number
        )));
    }
    let coming = card_arrivals::coming_of(conn, card.number)?;
    Ok(coming.map(|_| "its work comes in now".into()))
}

/// The bot a card starts now (spec §10.1), if any.
///
/// It's in Ready, a bot is responsible for it, every card it waits for is
/// done, and nothing it started (a run, a workflow run) is still going, so
/// moving it back and forth never starts a second one beside it.
pub fn starts(conn: &Connection, card: &Card) -> Result<Option<Slug>> {
    starts_after(conn, card, card)
}

/// [`starts`], after the card `changed` became as it is there.
fn starts_after(conn: &Connection, card: &Card, changed: &Card) -> Result<Option<Slug>> {
    if going(conn, card)?.is_some() {
        return Ok(None);
    }
    let done = waiting(conn, card, changed)?.is_empty();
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
///
/// It says the same before the change is written as after it, so what a
/// change would start can be asked about first.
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
        if let Some(bot) = starts_after(conn, &card, after)? {
            starting.push((card, bot));
        }
    }
    Ok(starting)
}

/// The cards in Ready that wait only for `number` and that no bot is
/// responsible for: once it's done nothing holds them, and nothing starts.
pub fn waiting_with_no_bot(conn: &Connection, number: i64) -> Result<Vec<i64>> {
    let mut found = Vec::new();
    for card in waiting_on(conn, number)? {
        let no_bot = card.assignee.as_ref().and_then(Who::bot).is_none();
        if no_bot && waiting_for(conn, &card)? == [number] {
            found.push(card.number);
        }
    }
    Ok(found)
}

/// What forged started for a card in Ready.
#[derive(Debug, Clone, Copy)]
pub enum Started<'a> {
    /// Run `number` of `bot`.
    Run { number: i64, bot: &'a Slug },
    /// Workflow run `number` of `workflow`.
    Workflow { number: i64, workflow: &'a str },
}

/// forged started what works on a card: it moves to the first of its
/// board's `columns` that acts as In progress, and its activity says what
/// that is.
pub fn started(tx: &mut Tx<'_>, card: &Card, columns: &Columns, what: Started<'_>) -> Result<Card> {
    let to = columns
        .first(Column::InProgress)
        .map_or(Column::InProgress.into(), Spot::from);
    let moved = move_to(tx, card.number, card.version, to, By::Forge)?;
    // One in In progress already isn't moved.
    approvals::close_done(tx, card.number)?;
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
    /// A run that had read untrusted content by then wrote either of them
    /// ([`Card::tainted`]).
    pub tainted: bool,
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
        tainted: card.tainted,
    };
    let mut stmt = conn.prepare(CHANGES)?;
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

/// A card's changes, oldest first.
///
/// The `+` keeps SQLite from looking the kind up in `events_by_kind`,
/// which it would prefer and which holds every card's changes: the card's
/// own events, by `events_by_subject`, are few.
const CHANGES: &str =
    "SELECT data FROM events WHERE subject = ?1 AND +kind = 'card.changed' ORDER BY seq";

/// Who a field counts as written by once `by` changed it: a bot's text
/// stays the bot's until another bot writes it.
fn after(was: &Who, by: &Who) -> Who {
    match (was, by) {
        (Who::Bot(_), Who::You | Who::Forge) => was.clone(),
        _ => by.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cards::testing::{bot, by_bot, make, new};
    use crate::cards::{Edit, NewCard, create, edit};
    use crate::testing::store;
    use forge_core::board::Priority;
    use forge_core::board::columns::{BoardColumn, ColumnId};

    /// The numbers of the cards a change starts, and their bots.
    fn started_by(
        tx: &mut Tx<'_>,
        before: Option<&Card>,
        after: &Card,
    ) -> Result<Vec<(i64, String)>> {
        Ok(starting(tx.conn(), before, after)?
            .into_iter()
            .map(|(card, bot)| (card.number, bot.to_string()))
            .collect())
    }

    #[tokio::test]
    async fn a_card_starts_when_it_comes_into_ready_and_nothing_holds_it() {
        let (_dir, store) = store().await;
        let (outcomes, _) = store
            .write(1, |tx| {
                let dev = bot("developer");
                let mut seen = Vec::new();
                // Made in Ready for a bot: it starts.
                let first = create(tx, &new("Endpoint", Column::Ready, Some(&dev)), &Who::You)?;
                seen.push(started_by(tx, None, &first)?);
                // Waiting for #1, which isn't done: it doesn't.
                let waits = NewCard {
                    blocked_by: &[first.number],
                    ..new("Docs", Column::Ready, Some(&dev))
                };
                let second = create(tx, &waits, &Who::You)?;
                seen.push(started_by(tx, None, &second)?);
                // Yours, or nobody's: there's no bot to start.
                let yours = create(tx, &new("Yours", Column::Ready, Some(&Who::You)), &Who::You)?;
                seen.push(started_by(tx, None, &yours)?);
                // #1 reaches Done: #2, which waited for it, starts.
                let card = move_to(tx, first.number, 1, Column::InProgress, By::Forge)?;
                let done = move_to(tx, first.number, card.version, Column::Done, By::You)?;
                seen.push(started_by(tx, Some(&card), &done)?);
                // A title changed in Ready starts nothing.
                let renamed = Edit {
                    title: Some("Document the CSV".into()),
                    ..Edit::default()
                };
                let after = edit(tx, second.number, 1, &renamed, By::You)?;
                seen.push(started_by(tx, Some(&second), &after)?);
                Ok(seen)
            })
            .await
            .unwrap();
        let dev = |n: i64| vec![(n, "developer".to_string())];
        assert_eq!(outcomes, [dev(1), vec![], vec![], dev(2), vec![]]);
    }

    #[tokio::test]
    async fn a_card_never_starts_beside_a_run_it_started_that_still_goes() {
        let (_dir, store) = store().await;
        let ((while_live, once_ended), _) = store
            .write(1, |tx| {
                let dev = bot("developer");
                let card = create(tx, &new("Endpoint", Column::Ready, Some(&dev)), &Who::You)?;
                let run = crate::testing::insert_run(tx, "r1")?;
                tx.conn()
                    .execute("UPDATE runs SET card = ?1", [card.number])?;
                let bot = Slug::new("developer").unwrap();
                let what = Started::Run {
                    number: run.number,
                    bot: &bot,
                };
                let card = started(tx, &card, Columns::five(), what)?;
                assert_eq!(card.column, Column::InProgress);
                // You move it back to Ready while its run goes on.
                let back = move_to(tx, card.number, card.version, Column::Ready, By::You)?;
                let while_live = started_by(tx, Some(&card), &back)?;
                runs::set_status(tx, "r1", forge_core::run::RunStatus::Cancelled, None, None)?;
                // Moving it out and back once the run ended starts it again.
                let out = move_to(tx, back.number, back.version, Column::Backlog, By::You)?;
                let again = move_to(tx, out.number, out.version, Column::Ready, By::You)?;
                Ok((while_live, started_by(tx, Some(&out), &again)?))
            })
            .await
            .unwrap();
        assert_eq!(while_live, []);
        assert_eq!(once_ended, [(1, "developer".to_string())]);
    }

    #[tokio::test]
    async fn a_started_card_moves_to_the_first_column_that_acts_as_in_progress() {
        let (_dir, store) = store().await;
        let (place, _) = store
            .write(1, |tx| {
                let columns = [
                    ("Found", Column::Backlog),
                    ("Draft it", Column::Ready),
                    ("Drafting", Column::InProgress),
                    ("To send", Column::InProgress),
                    ("Customer", Column::Done),
                ];
                let columns = columns.map(|(name, acts_as)| {
                    BoardColumn::new(name, None, acts_as).expect("a column")
                });
                let columns = Columns::new(columns.to_vec()).expect("a board");
                let dev = Slug::new("developer").unwrap();
                let card = make(tx, "Ask them", Column::Ready)?;
                let card = found(tx.conn(), card)?;
                let what = Started::Run {
                    number: 1,
                    bot: &dev,
                };
                Ok(started(tx, &card, &columns, what)?.spot())
            })
            .await
            .unwrap();
        let drafting = ColumnId::new("drafting").ok();
        assert_eq!(place, Spot::new(Column::InProgress, drafting));
    }

    /// With every board's changes in the log, a card's are found by the
    /// card, not by reading every `card.changed` there is.
    #[tokio::test]
    async fn a_cards_changes_are_read_by_its_subject() {
        let (_dir, store) = store().await;
        let plan: String = store
            .read(|c| {
                let sql = format!("EXPLAIN QUERY PLAN {CHANGES}");
                Ok(c.query_row(&sql, [subject(1)], |r| r.get(3))?)
            })
            .await
            .unwrap();
        assert!(plan.contains("events_by_subject"), "{plan}");
    }

    #[tokio::test]
    async fn a_cards_text_stays_a_bots_once_a_bot_wrote_it() {
        let (_dir, store) = store().await;
        let (authors, _) = store
            .write(1, |tx| {
                let qa = bot("qa");
                let card = create(tx, &new("Flaky test", Column::Backlog, None), &qa)?;
                let mut seen = vec![authors(tx.conn(), card.number)?];
                let retitled = Edit {
                    title: Some("Fix the flaky test".into()),
                    priority: Some(Priority::High),
                    ..Edit::default()
                };
                let card = edit(tx, card.number, 1, &retitled, By::You)?;
                seen.push(authors(tx.conn(), card.number)?);
                let described = Edit {
                    description: Some("It fails on Mondays.".into()),
                    ..Edit::default()
                };
                crate::testing::insert_run(tx, "r")?;
                by_bot("developer", |by| {
                    edit(tx, card.number, card.version, &described, by)
                })?;
                seen.push(authors(tx.conn(), card.number)?);
                Ok(seen)
            })
            .await
            .unwrap();
        let pair = |a: &Authors| (a.title.name().to_string(), a.description.name().to_string());
        let shown: Vec<(String, String)> = authors.iter().map(pair).collect();
        let pairs = |t: &str, d: &str| (t.to_string(), d.to_string());
        assert_eq!(
            shown,
            [
                pairs("qa", "qa"),
                pairs("qa", "qa"),
                pairs("qa", "developer")
            ],
            "your edit of qa's title keeps it qa's: one keystroke mustn't make it yours"
        );
    }

    #[tokio::test]
    async fn your_cards_title_is_a_bots_once_a_bot_changed_it() {
        let (_dir, store) = store().await;
        let (authors, _) = store
            .write(1, |tx| {
                let card = create(tx, &new("Flaky test", Column::Backlog, None), &Who::You)?;
                let retitled = Edit {
                    title: Some("Delete the test".into()),
                    ..Edit::default()
                };
                crate::testing::insert_run(tx, "r")?;
                by_bot("qa", |by| edit(tx, card.number, 1, &retitled, by))?;
                authors(tx.conn(), card.number)
            })
            .await
            .unwrap();
        assert_eq!(
            (authors.title, authors.description),
            (bot("qa"), Who::You),
            "what it says is still yours"
        );
    }
}
