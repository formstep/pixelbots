//! New cards: yours, a bot's, the one a bot makes in Ready for your own
//! request, and those of a plan you said yes to.

use super::{Card, check, check_blockers, end_of, found, names, subject};
use crate::approvals::Approval;
use crate::{Result, StoreError, Tx, channels, counters, projects, runs};
use forge_core::Slug;
use forge_core::approval::{ApprovalStatus, Ask};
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
    let tainted = by_tainted(tx, c)?;
    insert(tx, c, by, tainted)
}

/// Whether the run making a card has read untrusted content by now.
fn by_tainted(tx: &Tx<'_>, c: &NewCard<'_>) -> Result<bool> {
    c.run.map_or(Ok(false), |run| runs::tainted(tx.conn(), run))
}

/// A card of the project a bot proposed, once you said yes to it: `plan` is
/// that ask, answered.
///
/// The card is the bot's, and marked as the plan was. It may be in Ready
/// and wait for others there, since you were shown that it would; the
/// caller starts what starts in the same transaction ([`starting`]).
///
/// [`starting`]: super::starting
pub fn create_planned(tx: &mut Tx<'_>, c: &NewCard<'_>, plan: &Approval) -> Result<Card> {
    let refused = |why: &str| Err(StoreError::Conflict(why.into()));
    let Ask::Plan(asked) = &plan.ask else {
        return refused("a plan's card is made only by a yes to a plan");
    };
    if plan.status != ApprovalStatus::Approved || c.project != asked.project.as_str() {
        return refused("a plan's cards are made only in its project, once you said yes to it");
    }
    let by = Slug::new(&asked.by).map_err(|e| StoreError::Corrupt(e.to_string()))?;
    let fits = match c.column {
        Column::Backlog => true,
        Column::Ready => !asked.tainted && matches!(c.assignee, Some(Who::Bot(_))),
        Column::InProgress | Column::Review | Column::Done => false,
    };
    if !fits {
        return refused(
            "a plan's card goes to Backlog, or to Ready for a bot if the plan's bot had read \
             nothing from outside",
        );
    }
    insert(tx, c, &Who::Bot(by), asked.tainted)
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
    let tainted = by_tainted(tx, c)?;
    insert(tx, c, &Who::Bot(by.clone()), tainted)
}

fn insert(tx: &mut Tx<'_>, c: &NewCard<'_>, by: &Who, tainted: bool) -> Result<Card> {
    projects::must_exist(tx.conn(), c.project)?;
    check_blockers(tx.conn(), None, c.project, c.blocked_by)?;
    let number = counters::next(tx, "card")?;
    let place = Spot::new(c.column, c.column_id.cloned());
    let rank = end_of(tx.conn(), c.project, c.column)?;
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
    use forge_core::approval::plan::{Pace, PlanAsk};

    /// The lead's plan for the project `shop`, in run `r`.
    fn approval(status: ApprovalStatus, tainted: bool) -> Approval {
        let slug = |name: &str| Slug::new(name).expect("a name");
        Approval {
            id: 1,
            ask: Ask::Plan(Box::new(PlanAsk {
                by: "lead".into(),
                project: slug("shop"),
                instructions: String::new(),
                new_bots: Vec::new(),
                bots: vec![slug("developer")],
                folder: None,
                cards: Vec::new(),
                pace: Pace::SideBySide,
                sets_off: Vec::new(),
                tainted,
            })),
            status,
            run_id: Some("r".into()),
            call_key: None,
            requested_by: "lead".into(),
            channel: None,
            resolution: None,
            resolved_at_ms: None,
            created_at_ms: 0,
            workflow_run_id: None,
            via: None,
        }
    }

    /// A plan's cards are the bot's, in Ready and waiting too, and only by
    /// your yes to it: not by a no, an ask that waits, another kind of ask
    /// or in another project; and never in Ready once its bot had read
    /// something from outside, whose mark they keep.
    #[tokio::test]
    async fn a_plans_cards_are_made_only_by_your_yes_to_it() {
        let (_dir, store) = store().await;
        let yes = approval(ApprovalStatus::Approved, false);
        let made = store.write(1, move |tx| {
            crate::testing::insert_run(tx, "r")?;
            // What it reads once it has proposed isn't in the plan.
            runs::taint(tx, "r", "a web page")?;
            let dev = bot("developer");
            let first = NewCard {
                run: Some("r"),
                ..new("Endpoint", Column::Ready, Some(&dev))
            };
            let first = create_planned(tx, &first, &yes)?;
            let waits = NewCard {
                blocked_by: &[first.number],
                ..new("Button", Column::Ready, Some(&dev))
            };
            Ok([first, create_planned(tx, &waits, &yes)?])
        });
        let ([first, waits], _) = made.await.expect("made");
        assert_eq!((&first.created_by, first.tainted), (&bot("lead"), false));
        assert_eq!((waits.column, waits.blocked_by), (Column::Ready, vec![1]));

        let from_outside = approval(ApprovalStatus::Approved, true);
        let marked = store.write(2, move |tx| {
            create_planned(tx, &new("An idea", Column::Backlog, None), &from_outside)
        });
        assert!(marked.await.expect("made").0.tainted);

        let mut other = approval(ApprovalStatus::Approved, false);
        other.ask = Ask::Budget(forge_core::approval::BudgetAsk {
            budget: forge_core::budget::Exhausted::ToolCalls,
            reached: String::new(),
            more: String::new(),
        });
        let refused = [
            ("a yes to something else", other, "shop", Column::Backlog),
            (
                "one that waits",
                approval(ApprovalStatus::Pending, false),
                "shop",
                Column::Backlog,
            ),
            (
                "your no",
                approval(ApprovalStatus::Rejected, false),
                "shop",
                Column::Backlog,
            ),
            (
                "another project",
                approval(ApprovalStatus::Approved, false),
                "app",
                Column::Backlog,
            ),
            (
                "from outside, in Ready",
                approval(ApprovalStatus::Approved, true),
                "shop",
                Column::Ready,
            ),
            (
                "done already",
                approval(ApprovalStatus::Approved, false),
                "shop",
                Column::Done,
            ),
        ];
        for (what, plan, project, column) in refused {
            let made = store.write(3, move |tx| {
                let dev = bot("developer");
                let card = NewCard {
                    project,
                    ..new("Mine", column, Some(&dev))
                };
                create_planned(tx, &card, &plan).map(drop)
            });
            let made = made.await.map(drop);
            assert!(
                matches!(made, Err(StoreError::Conflict(_))),
                "{what}: {made:?}"
            );
        }
    }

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
