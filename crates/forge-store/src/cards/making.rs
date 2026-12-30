//! New cards: yours, a bot's, and the one a bot makes in Ready for your own
//! request.

use super::{Card, check, check_blockers, end_of, found, names, subject};
use crate::{Result, StoreError, Tx, channels, counters, runs};
use forge_core::Slug;
use forge_core::board::columns::{ColumnId, Spot};
use forge_core::board::{self, Change, Column, Due, Priority, Who};
use rusqlite::params;
use serde_json::json;

/// A card to make.
#[derive(Debug, Clone, Copy)]
pub struct NewCard<'a> {
    pub project: &'a str,
    pub column: Column,
    /// Which column of its board, if it names its own.
    pub column_id: Option<&'a ColumnId>,
    pub title: &'a str,
    pub description: &'a str,
    pub priority: Priority,
    pub labels: &'a [String],
    pub assignee: Option<&'a Who>,
    pub due: Option<Due>,
    pub blocked_by: &'a [i64],
    /// The run making it, whose taint it takes (spec §16.1); `None` when
    /// you or forged make it.
    pub run: Option<&'a str>,
}

pub fn create(tx: &mut Tx<'_>, c: &NewCard<'_>, by: &Who) -> Result<Card> {
    check(by, Change::Create(c.column))?;
    insert(tx, c, by)
}

/// A bot's card in Ready: the one a bot makes, for your own request.
///
/// Assigned to a bot and made by the run `c.run` that is your own request
/// (spec §9.3, ADR 15). It starts what you moving it there would; the
/// caller starts it in the same transaction ([`starting`]).
///
/// [`starting`]: super::starting
pub fn create_ready(
    tx: &mut Tx<'_>,
    c: &NewCard<'_>,
    by: &Slug,
    _: board::request::YourRequest,
) -> Result<Card> {
    let shaped = c.column == Column::Ready
        && matches!(c.assignee, Some(Who::Bot(_)))
        && c.run.is_some()
        && c.blocked_by.is_empty();
    if !shaped {
        return Err(StoreError::Conflict(
            "a bot's card in Ready is assigned to a bot, made by its run and waits for no card"
                .into(),
        ));
    }
    insert(tx, c, &Who::Bot(by.clone()))
}

fn insert(tx: &mut Tx<'_>, c: &NewCard<'_>, by: &Who) -> Result<Card> {
    check_blockers(tx.conn(), None, c.project, c.blocked_by)?;
    let number = counters::next(tx, "card")?;
    let place = Spot::new(c.column, c.column_id.cloned());
    let rank = end_of(tx.conn(), c.project, c.column)?;
    let tainted = match c.run {
        Some(run) => runs::tainted(tx.conn(), run)?,
        None => false,
    };
    let now = tx.now_ms();
    tx.conn().execute(
        "INSERT INTO cards (number, project, column_key, rank, title, description, priority,
             labels, assignee, blocked_by, version, created_by, created_at, updated_at, due,
             tainted, column_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 1, ?11, ?12, ?12, ?13, ?14, ?15)",
        params![
            number,
            c.project,
            c.column.as_str(),
            rank,
            c.title,
            c.description,
            c.priority.as_str(),
            json!(c.labels).to_string(),
            c.assignee.map(Who::to_text),
            json!(c.blocked_by).to_string(),
            by.to_text(),
            now,
            c.due.map(|d| d.to_string()),
            tainted,
            place.id().map(ColumnId::as_str),
        ],
    )?;
    channels::of_card(tx, number)?;
    let mut data = json!({
        "number": number,
        "title": c.title,
        "assignee": c.assignee.map(Who::to_text),
        "by": by.to_text(),
        // What a routine it starts leads on from (spec §9.1).
        "run": c.run,
    });
    names(&mut data, "column", &place);
    tx.event("card.created", &subject(number), data)?;
    found(tx.conn(), number)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cards::testing::{bot, make, new};
    use crate::testing::store;

    /// Your own request's run makes a card in Ready, only assigned to a
    /// bot, by that run, waiting for nothing (ADR 15); the bot's other
    /// ways in stay refused (`a_bot_never_puts_a_card_in_ready_…`).
    #[tokio::test]
    async fn your_request_s_bot_makes_a_card_in_ready_only_whole() {
        let (_dir, store) = store().await;
        let yours = board::request::YourRequest::of(
            &board::request::Requester {
                authorization: forge_core::authz::Authorization::YouConfirmed,
                mode: forge_core::run::RunMode::Interactive,
                cause: board::request::Cause::YourMessage,
                tainted: false,
                approved: false,
            },
            board::request::Start::NewCard,
        )
        .expect("your request");
        let po = Slug::new("lead").unwrap();
        let making = po.clone();
        let ((made, other), _) = store
            .write(1, move |tx| {
                crate::testing::insert_run(tx, "r")?;
                let other = make(tx, "Other", Column::Backlog)?;
                let dev = bot("developer");
                let card = NewCard {
                    run: Some("r"),
                    ..new("Export CSV", Column::Ready, Some(&dev))
                };
                Ok((create_ready(tx, &card, &making, yours)?, other))
            })
            .await
            .unwrap();
        assert_eq!(
            (made.column, made.created_by.to_text(), made.tainted),
            (Column::Ready, "bot:lead".to_string(), false)
        );
        let refused = [
            (
                "in Backlog",
                Column::Backlog,
                Some(bot("developer")),
                Some("r"),
                false,
            ),
            ("assigned to nobody", Column::Ready, None, Some("r"), false),
            (
                "assigned to you",
                Column::Ready,
                Some(Who::You),
                Some("r"),
                false,
            ),
            (
                "by no run",
                Column::Ready,
                Some(bot("developer")),
                None,
                false,
            ),
            (
                "waiting for a card",
                Column::Ready,
                Some(bot("developer")),
                Some("r"),
                true,
            ),
        ];
        for (what, column, assignee, run, waits) in refused {
            let po = po.clone();
            let refused = store
                .write(2, move |tx| {
                    let blocked = [other];
                    let card = NewCard {
                        run,
                        blocked_by: if waits { &blocked } else { &[] },
                        ..new("Mine", column, assignee.as_ref())
                    };
                    create_ready(tx, &card, &po, yours).map(|_| ())
                })
                .await;
            assert!(
                matches!(refused, Err(StoreError::Conflict(_))),
                "{what}: {refused:?}"
            );
        }
    }
}
