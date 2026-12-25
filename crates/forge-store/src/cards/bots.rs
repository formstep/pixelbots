//! Who changes a card: you, forged, or a bot in its run (spec §8.1, §9.3).
//!
//! A bot's change names its run, as its card and its comment do: what a
//! routine it starts leads on from (spec §9.1), and whose taint what it
//! writes takes (§16.1).

use super::{Card, current, moved};
use crate::{Result, StoreError, Tx};
use forge_core::Slug;
use forge_core::board::columns::Spot;
use forge_core::board::request::YourRequest;
use forge_core::board::{Column, Who};
use forge_core::redact::Redactor;

/// Who makes a change to a card: a bot only in a run, which the change
/// names.
#[derive(Debug, Clone, Copy)]
pub enum By<'a> {
    You,
    /// forged itself, as it starts a card.
    Forge,
    Bot(InRun<'a>),
}

/// A bot changing a card in its run.
#[derive(Debug, Clone, Copy)]
pub struct InRun<'a> {
    pub bot: &'a Slug,
    pub run: &'a str,
    /// Removed from a text it replaces, which the card's activity keeps.
    pub secrets: &'a Redactor,
}

impl By<'_> {
    pub(super) fn who(&self) -> Who {
        match self {
            Self::You => Who::You,
            Self::Forge => Who::Forge,
            Self::Bot(b) => Who::Bot(b.bot.clone()),
        }
    }

    /// A change's event: `data`, by whom, and in which run if it's a bot's.
    pub(super) fn event(&self, mut data: serde_json::Value) -> serde_json::Value {
        data["by"] = self.who().to_text().into();
        if let Self::Bot(b) = self {
            data["run"] = b.run.into();
        }
        data
    }
}

/// A bot's move that is yours, for your own request (spec §9.3, ADR 15,
/// ADR 46): a card into Ready, or to Done.
///
/// It does what your own move would; the caller starts what it starts in
/// the same transaction ([`super::starting`]). To any other column a move
/// starts nothing, so it's refused here: it's [`super::move_to`]'s.
pub fn move_as_you(
    tx: &mut Tx<'_>,
    number: i64,
    version: i64,
    to: impl Into<Spot>,
    by: InRun<'_>,
    _: YourRequest,
) -> Result<Card> {
    let to = to.into();
    match to.acts_as() {
        Column::Ready | Column::Done => {}
        Column::Backlog | Column::InProgress | Column::Review => {
            return Err(StoreError::Conflict(
                "a bot's move for your request is into Ready or to Done".into(),
            ));
        }
    }
    let card = current(tx.conn(), number, version)?;
    moved(tx, card, &to, By::Bot(by))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cards::testing::{as_bot, bot, by_bot, make, new};
    use crate::cards::{Edit, NewCard, Set, create, edit, get, move_to, starting};
    use crate::runs;
    use crate::testing::{insert_run, store};
    use forge_core::board::columns::ColumnId;
    use forge_core::board::request::{Cause, Requester, Start};
    use forge_core::board::{self, Priority};
    use serde_json::json;

    fn yours() -> YourRequest {
        let run = Requester {
            authorization: forge_core::authz::Authorization::YouConfirmed,
            mode: forge_core::run::RunMode::Interactive,
            cause: Cause::YourMessage,
            tainted: false,
            approved: false,
        };
        YourRequest::of(&run, Start::Ready).expect("your request")
    }

    fn titled(title: &str) -> Edit {
        Edit {
            title: Some(title.into()),
            ..Edit::default()
        }
    }

    #[tokio::test]
    async fn a_bots_change_names_its_run_and_what_it_replaced_and_yours_doesnt() {
        let (_dir, store) = store().await;
        let (_, events) = store
            .write(1, |tx| {
                insert_run(tx, "r")?;
                let n = make(tx, "Export CSV", Column::Backlog)?;
                let all = Edit {
                    description: Some("GET /orders.csv with key hunter2hunter2".into()),
                    priority: Some(Priority::High),
                    ..titled("Export orders")
                };
                edit(tx, n, 1, &all, By::You)?;
                move_to(tx, n, 2, Column::Review, By::You)?;
                let again = Edit {
                    description: Some("GET /orders".into()),
                    labels: Some(vec!["api".into()]),
                    ..Edit::default()
                };
                let (qa, secrets) = (
                    Slug::new("qa").unwrap(),
                    Redactor::new(["hunter2hunter2".to_string()]),
                );
                let by = InRun {
                    bot: &qa,
                    run: "r",
                    secrets: &secrets,
                };
                edit(tx, n, 3, &again, By::Bot(by))?;
                edit(tx, n, 4, &titled("Export"), By::Bot(by))?;
                move_to(tx, n, 5, Column::Backlog, By::Bot(by))
            })
            .await
            .unwrap();
        let data: Vec<_> = events
            .into_iter()
            .filter(|e| ["card.changed", "card.moved"].contains(&e.kind.as_str()))
            .map(|e| e.data)
            .collect();
        assert_eq!(
            data,
            [
                json!({ "number": 1, "changed": ["title", "description", "priority"],
                    "assignee": null, "by": "you" }),
                json!({ "number": 1, "from": "backlog", "to": "review", "by": "you" }),
                json!({ "number": 1, "changed": ["description", "labels"], "assignee": null,
                    "by": "bot:qa", "run": "r",
                    "was": { "description": "GET /orders.csv with key [redacted]" } }),
                json!({ "number": 1, "changed": ["title"], "assignee": null, "by": "bot:qa",
                    "run": "r", "was": { "title": "Export orders" } }),
                json!({ "number": 1, "from": "review", "to": "backlog", "by": "bot:qa",
                    "run": "r" }),
            ]
        );
    }

    /// What a tainted run wrote taints who reads it, so a card whose title
    /// or description it wrote is marked, and stays so whoever edits it
    /// next (spec §16.1).
    #[tokio::test]
    async fn a_text_a_tainted_run_wrote_marks_its_card_for_good() {
        let (_dir, store) = store().await;
        let (marked, _) = store
            .write(1, |tx| {
                insert_run(tx, "r")?;
                let n = make(tx, "Export CSV", Column::Backlog)?;
                let mut marked = Vec::new();
                let mut then = |tx: &mut Tx<'_>, e: Edit| {
                    let version = get(tx.conn(), n)?.expect("the card").version;
                    let card = by_bot("qa", |by| edit(tx, n, version, &e, by))?;
                    marked.push(card.tainted);
                    Ok::<_, StoreError>(())
                };
                then(tx, titled("By a clean run"))?;
                runs::taint(tx, "r", "a web page")?;
                then(
                    tx,
                    Edit {
                        priority: Some(Priority::High),
                        assignee: Some(Set::To(bot("developer"))),
                        ..Edit::default()
                    },
                )?;
                then(tx, titled("By a tainted run"))?;
                tx.conn()
                    .execute("UPDATE runs SET tainted = 0 WHERE id = 'r'", [])?;
                then(tx, titled("By a clean run again"))?;
                let version = get(tx.conn(), n)?.expect("the card").version;
                marked.push(edit(tx, n, version, &titled("By you"), By::You)?.tainted);

                let other = make(tx, "Rotate keys", Column::Backlog)?;
                tx.conn()
                    .execute("UPDATE runs SET tainted = 1 WHERE id = 'r'", [])?;
                let described = Edit {
                    description: Some("Do this".into()),
                    ..Edit::default()
                };
                let card = by_bot("qa", |by| edit(tx, other, 1, &described, by))?;
                marked.push(card.tainted);
                Ok(marked)
            })
            .await
            .unwrap();
        assert_eq!(marked, [false, false, true, true, true, true]);
    }

    /// A card in Ready waits for `blocked_by`: for `assignee`.
    fn waits(tx: &mut Tx<'_>, blocked_by: &[i64], assignee: Option<&Who>) -> Result<i64> {
        let card = NewCard {
            blocked_by,
            ..new("Docs", Column::Ready, assignee)
        };
        Ok(create(tx, &card, &Who::You)?.number)
    }

    /// Whether a card waits for it or not, and into whichever of a board's
    /// columns acts as Done.
    #[tokio::test]
    async fn a_bot_puts_no_card_in_done_but_for_your_request() {
        let (_dir, store) = store().await;
        let ((first, second), _) = store
            .write(1, |tx| {
                insert_run(tx, "r")?;
                let first = make(tx, "Endpoint", Column::Review)?;
                let second = make(tx, "Button", Column::Review)?;
                waits(tx, &[first, second], Some(&bot("developer")))?;
                // With no bot, it starts nobody.
                waits(tx, &[first], None)?;
                Ok((first, second))
            })
            .await
            .unwrap();
        let why = board::Refusal::OnlyYouFinishCards.to_string();
        let not_yours = |refused: Result<_>| {
            assert!(
                matches!(&refused, Err(StoreError::Conflict(w)) if *w == why),
                "{refused:?}"
            );
        };
        let closed = ColumnId::new("closed").expect("an id");
        for to in [
            Spot::from(Column::Done),
            Spot::new(Column::Done, Some(closed)),
        ] {
            // The other still holds it, so it would start nothing.
            let refused = store.write(2, move |tx| {
                by_bot("lead", |by| move_to(tx, first, 1, to, by).map(drop))
            });
            not_yours(refused.await.map(drop));
        }
        let made = store.write(2, |tx| {
            let done = new("Done already", Column::Done, None);
            create(tx, &done, &bot("lead")).map(drop)
        });
        not_yours(made.await.map(drop));
        store
            .write(3, move |tx| move_to(tx, first, 1, Column::Done, By::You))
            .await
            .expect("your move");
        // Now it would start one.
        let refused = store.write(3, move |tx| {
            by_bot("lead", |by| {
                move_to(tx, second, 1, Column::Done, by).map(drop)
            })
        });
        not_yours(refused.await.map(drop));
        let ((before, after, would, does), _) = store
            .write(4, move |tx| {
                let before = get(tx.conn(), second)?.expect("the card");
                let as_done = before.moved_to(Column::Done);
                let numbers = |found: Vec<(Card, Slug)>| -> Vec<(i64, String)> {
                    found
                        .into_iter()
                        .map(|(c, b)| (c.number, b.to_string()))
                        .collect()
                };
                let would = numbers(starting(tx.conn(), Some(&before), &as_done)?);
                let after = as_bot("lead", |by| {
                    move_as_you(tx, second, 1, Column::Done, by, yours())
                })?;
                let does = numbers(starting(tx.conn(), Some(&before), &after)?);
                Ok((before.column, after.column, would, does))
            })
            .await
            .unwrap();
        assert_eq!((before, after), (Column::Review, Column::Done));
        assert_eq!(would, [(3, "developer".to_string())]);
        assert_eq!(would, does, "said the same before it was written");
    }

    #[tokio::test]
    async fn your_requests_bot_moves_a_card_into_ready() {
        let (_dir, store) = store().await;
        let (moved, events) = store
            .write(1, |tx| {
                insert_run(tx, "r")?;
                let n = make(tx, "Export CSV", Column::Backlog)?;
                as_bot("lead", |by| {
                    move_as_you(tx, n, 1, Column::Ready, by, yours())
                })
            })
            .await
            .unwrap();
        assert_eq!((moved.column, moved.version), (Column::Ready, 2));
        let last = &events.last().expect("an event").data;
        assert_eq!(
            (&last["by"], &last["run"]),
            (&json!("bot:lead"), &json!("r"))
        );
    }

    /// Your request lets a bot start work, and nothing else past the rules
    /// for its moves: one to a column where no card starts isn't written.
    #[tokio::test]
    async fn a_move_for_your_request_is_into_ready_or_to_done() {
        let (_dir, store) = store().await;
        let (n, _) = store
            .write(1, |tx| {
                insert_run(tx, "r")?;
                make(tx, "Export CSV", Column::Ready)
            })
            .await
            .unwrap();
        for column in [Column::Backlog, Column::InProgress, Column::Review] {
            let refused = store
                .write(2, move |tx| {
                    as_bot("lead", |by| move_as_you(tx, n, 1, column, by, yours()))
                })
                .await;
            assert!(
                matches!(&refused, Err(StoreError::Conflict(why))
                    if why == "a bot's move for your request is into Ready or to Done"),
                "{column:?}: {refused:?}"
            );
            let card = store.read(move |c| get(c, n)).await.unwrap();
            let card = card.expect("the card");
            assert_eq!((card.column, card.version), (Column::Ready, 1));
        }
    }
}
