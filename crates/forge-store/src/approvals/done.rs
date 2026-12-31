//! Whether a card whose work ended is done (spec §8.4, §10.1, ADR 46, 65):
//! one open ask per card at most.
//!
//! It's kept with the run that ended, for that run's project, and outlives
//! it. It closes when the card is moved or worked on again, by any bot
//! ([`close_done`]), whoever does that: both are the store's to write, so no
//! ask is left open about a card that isn't as it was. Whether it comes back
//! is [`crate::cards::finished`]'s to say.

use super::{Approval, COLUMNS, NewApproval, answer_from, ask, close, from_row};
use crate::runs::Run;
use crate::{Result, Tx};
use forge_core::approval::{Ask, Closed, DoneAsk, Resolution, Via, YesNo};
use forge_core::caller::Caller;
use forge_core::chat::Place;
use rusqlite::{Connection, OptionalExtension};

/// The open ask whether card `number` is done, if there is one.
pub fn open_done(conn: &Connection, number: i64) -> Result<Option<Approval>> {
    Ok(conn
        .prepare_cached(&format!(
            "SELECT {COLUMNS} FROM approvals
             WHERE kind = 'done' AND status = 'pending' AND json_extract(payload, '$.card') = ?1"
        ))?
        .query_row([number], from_row)
        .optional()?)
}

/// Whether your last answer about card `number` is that it isn't done.
pub(crate) fn last_said_not_done(conn: &Connection, number: i64) -> Result<bool> {
    let last: Option<bool> = conn
        .prepare_cached(
            "SELECT status = 'rejected' FROM approvals
             WHERE kind = 'done' AND status IN ('approved', 'rejected')
                 AND json_extract(payload, '$.card') = ?1
             ORDER BY id DESC LIMIT 1",
        )?
        .query_row([number], |r| r.get(0))
        .optional()?;
    Ok(last == Some(true))
}

/// Ask whether a card is done, now that its work has ended; `run` is the
/// last that a bot did on it, if one did. It takes the place of one that's
/// open.
pub fn ask_done(tx: &mut Tx<'_>, asked: DoneAsk, run: Option<&Run>) -> Result<Approval> {
    if let Some(open) = open_done(tx.conn(), asked.card)? {
        close(tx, open.id, Closed::Superseded, "forge")?;
    }
    let channel = Place::Card(asked.card).to_string();
    let new = NewApproval {
        ask: &Ask::Done(Box::new(asked)),
        run_id: run.map(|r| r.id.as_str()),
        call_key: None,
        requested_by: run.map_or("forge", |r| r.bot.as_str()),
        channel: Some(&channel),
    };
    ask(tx, new)
}

/// What you wrote on card `number` has its bot work on: your no, if you're
/// asked whether it's done, given `by` where you wrote it.
pub fn not_done(tx: &mut Tx<'_>, number: i64, by: Caller) -> Result<()> {
    if let Some(open) = open_done(tx.conn(), number)? {
        let no = Resolution::yes_no(YesNo::No);
        answer_from(tx, open.id, &no, Via::of(by).as_ref())?;
    }
    Ok(())
}

/// Card `number` was moved, or is worked on again: whether it's done isn't
/// asked now.
pub fn close_done(tx: &mut Tx<'_>, number: i64) -> Result<()> {
    if let Some(open) = open_done(tx.conn(), number)? {
        close(tx, open.id, Closed::Expired, "forge")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::approvals::get;
    use crate::cards::{self, By, Started};
    use crate::testing::{insert_run, store};
    use forge_core::Slug;
    use forge_core::approval::{AfterDone, ApprovalStatus};
    use forge_core::board::Column;
    use forge_core::board::columns::Columns;

    fn done(card: i64) -> DoneAsk {
        DoneAsk {
            card,
            version: 1,
            title: "Export CSV".into(),
            workflow: None,
            said: None,
            tainted: false,
            edited: Vec::new(),
            branch: None,
            after: AfterDone::default(),
            changed: None,
            agreed: None,
            missed: None,
        }
    }

    /// However many runs of a card end, you're asked once, of the last.
    #[tokio::test]
    async fn a_card_has_one_open_ask_whether_its_done() {
        let (_dir, store) = store().await;
        let ((first, second, other, open), _) = store
            .write(5, |tx| {
                let run = insert_run(tx, "r")?;
                let next = insert_run(tx, "next")?;
                let first = ask_done(tx, done(1), Some(&run))?;
                let other = ask_done(tx, done(2), None)?;
                let second = ask_done(tx, done(1), Some(&next))?;
                Ok((first.id, second, other, open_done(tx.conn(), 1)?))
            })
            .await
            .unwrap();
        assert_eq!(open.as_ref(), Some(&second));
        assert_eq!(second.run_id.as_deref(), Some("next"));
        assert_eq!(second.channel.as_deref(), Some("#1"));
        assert_eq!(
            (other.requested_by.as_str(), other.status),
            ("forge", ApprovalStatus::Pending)
        );
        let first = store.read(move |c| get(c, first)).await.unwrap().unwrap();
        assert_eq!(first.status, ApprovalStatus::Superseded);
    }

    /// Whoever moves the card or starts its work, no ask stays open about
    /// it; one about another card does.
    #[tokio::test]
    async fn the_ask_goes_when_the_card_is_moved_or_worked_on_again() {
        let (_dir, store) = store().await;
        store
            .write(5, |tx| {
                let mut numbers = Vec::new();
                for title in ["Export CSV", "Orders table"] {
                    let n = cards::testing::make(tx, title, Column::InProgress)?;
                    ask_done(tx, done(n), None)?;
                    numbers.push(n);
                }
                let (n, other) = (numbers[0], numbers[1]);
                // An edit leaves it: your answer is checked against it.
                let edit = cards::Edit {
                    title: Some("Export".into()),
                    ..cards::Edit::default()
                };
                let card = cards::edit(tx, n, 1, &edit, By::You)?;
                assert!(open_done(tx.conn(), n)?.is_some());

                let card = cards::move_to(tx, n, card.version, Column::Review, By::You)?;
                assert_eq!(open_done(tx.conn(), n)?, None);
                let card = cards::move_to(tx, n, card.version, Column::InProgress, By::You)?;

                // In In progress already, starting it moves it nowhere.
                ask_done(tx, done(n), None)?;
                let developer = Slug::new("developer").expect("an id");
                let run = Started::Run {
                    number: 7,
                    bot: &developer,
                };
                cards::started(tx, &card, Columns::five(), run)?;
                assert_eq!(open_done(tx.conn(), n)?, None);
                assert!(open_done(tx.conn(), other)?.is_some());
                Ok(())
            })
            .await
            .unwrap();
    }
}
