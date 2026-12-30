//! The board's cards (spec §10.1).
//!
//! Every change is an event on the card's subject `card:<n>`
//! (`card.created`, `card.changed`, `card.moved`), and those events are its
//! activity. What's written on a card is a message, in `messages`.
//!
//! A change names the version it was made from: a card changed since is
//! refused, so two edits never silently overwrite each other. Every change
//! also passes [`board::check_change`] here, the one place cards are
//! written, so no caller can put a card in Ready for a bot, or let one
//! there start. A bot does so only with your own request ([`create_ready`],
//! [`move_as_you`]).
//!
//! Who makes a change, and a bot's in its run, is in `bots`.
//!
//! Which cards a change starts, and who wrote what a started card asks,
//! are in `ready` ([`starting`], [`authors`]); starting them is the
//! daemon's. Reading every board at once (a [`search`], the [`counts`]) is
//! in `boards`.

mod backlog;
mod boards;
pub use backlog::{for_scheduling, untouched};
mod bots;
pub mod finished;
mod held;
mod moved;
mod ready;

pub use boards::{Count, Scope, counts, numbers, on_every_board, open, open_of, search, titles};
pub use bots::{By, InRun, move_as_you};
pub use held::{held, hold, is_held, let_go};
pub use moved::{Moved, moved_since};
pub use ready::{
    Authors, Started, authors, going, not_workable, started, starting, starts, waiting_for,
    waiting_with_no_bot,
};

use crate::{Result, StoreError, Tx, channels, counters, named, named_if_any, runs, unknown};
use forge_core::Slug;
use forge_core::board::columns::{ColumnId, Spot};
use forge_core::board::{self, Change, Column, Due, Priority, Readiness, Who};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde_json::json;

/// A card as kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    pub number: i64,
    /// The project whose board it's on.
    pub project: String,
    /// What its column acts as: all that a rule reads (ADR 39).
    pub column: Column,
    /// Which column of its board it was put in, where that isn't one of the
    /// five; the board may have it no more ([`Card::spot`]).
    pub column_id: Option<ColumnId>,
    pub title: String,
    pub description: String,
    pub priority: Priority,
    pub labels: Vec<String>,
    /// Who is responsible for it.
    pub assignee: Option<Who>,
    pub due: Option<Due>,
    /// The cards it waits for.
    pub blocked_by: Vec<i64>,
    pub version: i64,
    pub created_by: Who,
    pub created_at: i64,
    pub updated_at: i64,
    /// Made by a run that had read untrusted content by then (spec
    /// §16.1), or its title or description written by one since: a run that
    /// reads it is tainted too.
    pub tainted: bool,
    /// The workflow it starts in Ready, if you named one (spec §10.1).
    pub workflow: Option<String>,
}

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

/// A new value for a field that may be empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Set<T> {
    Clear,
    To(T),
}

impl<T: Clone> Set<T> {
    pub fn applied(edit: Option<&Self>, current: Option<&T>) -> Option<T> {
        match edit {
            None => current.cloned(),
            Some(Self::Clear) => None,
            Some(Self::To(value)) => Some(value.clone()),
        }
    }
}

/// A change to a card's fields; `None` keeps a field as it is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Edit {
    pub title: Option<String>,
    pub description: Option<String>,
    pub priority: Option<Priority>,
    pub labels: Option<Vec<String>>,
    pub assignee: Option<Set<Who>>,
    pub due: Option<Set<Due>>,
    pub blocked_by: Option<Vec<i64>>,
    pub workflow: Option<Set<String>>,
}

const COLUMNS: &str = "number, project, column_key, title, description, priority, labels, \
    assignee, blocked_by, version, created_by, created_at, updated_at, due, tainted, workflow, \
    column_id";

fn json<T: serde::de::DeserializeOwned>(r: &Row<'_>, at: usize) -> rusqlite::Result<T> {
    let text: String = r.get(at)?;
    serde_json::from_str(&text).map_err(|e| unknown("list", &format!("{text}: {e}")))
}

fn from_row(r: &Row<'_>) -> rusqlite::Result<Card> {
    Ok(Card {
        number: r.get(0)?,
        project: r.get(1)?,
        column: named(r, 2, "column", Column::parse)?,
        title: r.get(3)?,
        description: r.get(4)?,
        priority: named(r, 5, "priority", Priority::parse)?,
        labels: json(r, 6)?,
        assignee: named_if_any(r, 7, "actor", Who::parse)?,
        due: named_if_any(r, 13, "due date", board::parse_due)?,
        blocked_by: json(r, 8)?,
        version: r.get(9)?,
        created_by: named(r, 10, "actor", Who::parse)?,
        created_at: r.get(11)?,
        updated_at: r.get(12)?,
        tainted: r.get(14)?,
        workflow: r.get(15)?,
        column_id: named_if_any(r, 16, "column", |id| ColumnId::new(id).ok())?,
    })
}

/// The rank after the last card in a column that acts as `column`: a card
/// whose own is gone is shown among them, in the same order.
fn end_of(conn: &Connection, project: &str, column: Column) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COALESCE(MAX(rank), 0) + 1 FROM cards
         WHERE project = ?1 AND column_key = ?2",
        params![project, column.as_str()],
        |r| r.get(0),
    )?)
}

fn check(by: &Who, change: Change) -> Result<()> {
    board::check_change(by, change).map_err(|refusal| StoreError::Conflict(refusal.to_string()))
}

/// The cards `blocked_by` names must exist on the same board, and waiting
/// for them must never come back round to `card`.
fn check_blockers(
    conn: &Connection,
    card: Option<i64>,
    project: &str,
    blocked_by: &[i64],
) -> Result<()> {
    let mut seen = Vec::new();
    let mut next: Vec<i64> = blocked_by.to_vec();
    while let Some(other) = next.pop() {
        if Some(other) == card {
            return Err(StoreError::Conflict(format!(
                "card #{other} would wait for itself"
            )));
        }
        if seen.contains(&other) {
            continue;
        }
        seen.push(other);
        let found = found(conn, other)?;
        if blocked_by.contains(&other) && found.project != project {
            return Err(StoreError::Conflict(format!(
                "card #{other} is on another board"
            )));
        }
        next.extend(found.blocked_by);
    }
    Ok(())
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

/// Add `place` to an event's `data` as `key`: what its column acts as, and
/// its id as `<key>_id` where that isn't one of the five.
fn names(data: &mut serde_json::Value, key: &str, place: &Spot) {
    data[key] = place.acts_as().as_str().into();
    if let Some(id) = place.id() {
        data[format!("{key}_id")] = id.as_str().into();
    }
}

/// The spot an event's `data` has as `key`, as [`names`] wrote it.
pub fn spot_in(data: &serde_json::Value, key: &str) -> Option<Spot> {
    let acts_as = Column::parse(data[key].as_str()?)?;
    let id = data[format!("{key}_id")].as_str();
    Some(Spot::new(acts_as, id.and_then(|id| ColumnId::new(id).ok())))
}

pub fn get(conn: &Connection, number: i64) -> Result<Option<Card>> {
    Ok(conn
        .query_row(
            &format!("SELECT {COLUMNS} FROM cards WHERE number = ?1"),
            [number],
            from_row,
        )
        .optional()?)
}

/// The cards of a project's board, column by column, each in its order.
pub fn on_board(conn: &Connection, project: &str) -> Result<Vec<Card>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLUMNS} FROM cards WHERE project = ?1 ORDER BY rank, number"
    ))?;
    let cards = stmt.query_map([project], from_row)?;
    Ok(by_column(cards.collect::<rusqlite::Result<_>>()?))
}

/// `cards` by what their column acts as, left to right, in the order they
/// come in otherwise.
fn by_column(mut cards: Vec<Card>) -> Vec<Card> {
    cards.sort_by_key(|c| Column::ALL.iter().position(|col| *col == c.column));
    cards
}

impl Card {
    /// The card as a move to `place` would leave it.
    #[must_use]
    pub fn moved_to(&self, place: impl Into<Spot>) -> Self {
        let place = place.into();
        Self {
            column: place.acts_as(),
            column_id: place.id().cloned(),
            ..self.clone()
        }
    }

    /// Where it is; its board's [`Columns::shown`] says which column that
    /// is there now.
    ///
    /// [`Columns::shown`]: forge_core::board::columns::Columns::shown
    pub fn spot(&self) -> Spot {
        Spot::new(self.column, self.column_id.clone())
    }

    /// Whether it's in Done, or in another column that acts as Done.
    pub fn is_done(&self) -> bool {
        self.column == Column::Done
    }

    fn readiness(&self) -> Readiness<'_> {
        Readiness {
            column: self.column,
            assignee: self.assignee.as_ref(),
            blocked_by: &self.blocked_by,
        }
    }
}

/// Whether an edit gives a field a new value.
fn differs<T: PartialEq>(new: Option<&T>, old: &T) -> bool {
    new.is_some_and(|new| new != old)
}

/// Change a card's fields, if it's still at `version`.
///
/// A title or a description a bot replaces is kept in the change's event,
/// so nothing you wrote is lost to a bot. Written by a run that has read
/// untrusted content, it marks the card so (spec §16.1), and no later
/// change takes the mark away.
pub fn edit(tx: &mut Tx<'_>, number: i64, version: i64, e: &Edit, by: By<'_>) -> Result<Card> {
    let card = current(tx.conn(), number, version)?;
    let assignee = Set::applied(e.assignee.as_ref(), card.assignee.as_ref());
    let due = Set::applied(e.due.as_ref(), card.due.as_ref());
    let workflow = Set::applied(e.workflow.as_ref(), card.workflow.as_ref());
    let title = differs(e.title.as_ref(), &card.title);
    let description = differs(e.description.as_ref(), &card.description);
    let blocked_by = differs(e.blocked_by.as_ref(), &card.blocked_by);
    let changed: Vec<&str> = [
        ("title", title),
        ("description", description),
        ("priority", differs(e.priority.as_ref(), &card.priority)),
        ("labels", differs(e.labels.as_ref(), &card.labels)),
        ("assignee", assignee != card.assignee),
        ("due", due != card.due),
        ("blocked_by", blocked_by),
        ("workflow", workflow != card.workflow),
    ]
    .into_iter()
    .filter_map(|(field, changed)| changed.then_some(field))
    .collect();
    if changed.is_empty() {
        return Ok(card);
    }
    let defines_work = title
        || description
        || blocked_by
        || assignee != card.assignee
        || workflow != card.workflow;
    check(
        &by.who(),
        Change::Edit {
            column: card.column,
            defines_work,
        },
    )?;
    if let Some(blocked_by) = &e.blocked_by {
        check_blockers(tx.conn(), Some(number), &card.project, blocked_by)?;
    }
    let tainted = match by {
        By::Bot(b) if title || description => runs::tainted(tx.conn(), b.run)?,
        By::You | By::Forge | By::Bot(_) => false,
    };
    tx.conn().execute(
        "UPDATE cards SET title = ?2, description = ?3, priority = ?4, labels = ?5,
             assignee = ?6, blocked_by = ?7, due = ?8, workflow = ?10, tainted = tainted OR ?11,
             version = version + 1, updated_at = ?9
         WHERE number = ?1",
        params![
            number,
            e.title.as_ref().unwrap_or(&card.title),
            e.description.as_ref().unwrap_or(&card.description),
            e.priority.unwrap_or(card.priority).as_str(),
            json!(e.labels.as_ref().unwrap_or(&card.labels)).to_string(),
            assignee.as_ref().map(Who::to_text),
            json!(e.blocked_by.as_ref().unwrap_or(&card.blocked_by)).to_string(),
            due.map(|d| d.to_string()),
            tx.now_ms(),
            workflow,
            tainted,
        ],
    )?;
    let mut data = json!({
        "number": number,
        "changed": changed,
        "assignee": assignee.as_ref().map(Who::to_text),
    });
    if let By::Bot(b) = by {
        for (field, replaced, was) in [
            ("title", title, &card.title),
            ("description", description, &card.description),
        ] {
            if replaced {
                data["was"][field] = b.secrets.redact(was).into();
            }
        }
    }
    tx.event("card.changed", &subject(number), by.event(data))?;
    found(tx.conn(), number)
}

/// Move a card to the end of a column, if it's still at `version`.
pub fn move_to(
    tx: &mut Tx<'_>,
    number: i64,
    version: i64,
    to: impl Into<Spot>,
    by: By<'_>,
) -> Result<Card> {
    let to = to.into();
    let card = current(tx.conn(), number, version)?;
    let change = Change::Move {
        from: card.column,
        to: to.acts_as(),
    };
    if card.spot() != to {
        check(&by.who(), change)?;
    }
    moved(tx, card, &to, by)
}

/// A checked move, written.
fn moved(tx: &mut Tx<'_>, card: Card, to: &Spot, by: By<'_>) -> Result<Card> {
    let from = card.spot();
    if from == *to {
        return Ok(card);
    }
    let number = card.number;
    let rank = end_of(tx.conn(), &card.project, to.acts_as())?;
    tx.conn().execute(
        "UPDATE cards SET column_key = ?2, column_id = ?3, rank = ?4, version = version + 1,
             updated_at = ?5
         WHERE number = ?1",
        params![
            number,
            to.acts_as().as_str(),
            to.id().map(ColumnId::as_str),
            rank,
            tx.now_ms()
        ],
    )?;
    let mut data = json!({ "number": number });
    names(&mut data, "from", &from);
    names(&mut data, "to", to);
    tx.event("card.moved", &subject(number), by.event(data))?;
    finished::moved(tx, &card, to, by)?;
    held::let_go(tx, number)?;
    let after = found(tx.conn(), number)?;
    crate::reports::after_move(tx, &card, &after)?;
    Ok(after)
}

/// The events subject of a card.
pub fn subject(number: i64) -> String {
    format!("card:{number}")
}

fn found(conn: &Connection, number: i64) -> Result<Card> {
    get(conn, number)?.ok_or_else(|| StoreError::NotFound(format!("there's no card #{number}")))
}

/// The card, if nobody changed it since `version`.
fn current(conn: &Connection, number: i64, version: i64) -> Result<Card> {
    let card = found(conn, number)?;
    if card.version != version {
        return Err(StoreError::Conflict(format!(
            "card #{number} changed since you opened it (version {version}, now {}); \
             open it again",
            card.version
        )));
    }
    Ok(card)
}

/// The cards the tests of this module and its parts start from.
#[cfg(test)]
pub(crate) mod testing {
    use super::{By, Column, InRun, NewCard, Priority, Who, create};
    use crate::{Result, Tx};
    use forge_core::Slug;
    use forge_core::redact::Redactor;

    pub fn bot(id: &str) -> Who {
        Who::Bot(Slug::new(id).unwrap())
    }

    /// A change by the bot `id` in the run `r`, which
    /// [`crate::testing::insert_run`] makes.
    pub fn as_bot<T>(id: &str, change: impl FnOnce(InRun<'_>) -> T) -> T {
        let (bot, secrets) = (Slug::new(id).unwrap(), Redactor::default());
        change(InRun {
            bot: &bot,
            run: "r",
            secrets: &secrets,
        })
    }

    /// [`as_bot`], for a change you could make too.
    pub fn by_bot<T>(id: &str, change: impl FnOnce(By<'_>) -> T) -> T {
        as_bot(id, |bot| change(By::Bot(bot)))
    }

    pub fn new<'a>(title: &'a str, column: Column, assignee: Option<&'a Who>) -> NewCard<'a> {
        NewCard {
            project: "shop",
            column,
            column_id: None,
            title,
            description: "",
            priority: Priority::Normal,
            labels: &[],
            assignee,
            due: None,
            blocked_by: &[],
            run: None,
        }
    }

    pub fn make(tx: &mut Tx<'_>, title: &str, column: Column) -> Result<i64> {
        Ok(create(tx, &new(title, column, None), &Who::You)?.number)
    }
}

#[cfg(test)]
mod tests {
    use super::testing::{bot, by_bot, make, new};
    use super::*;
    use crate::testing::store;

    #[tokio::test]
    async fn cards_are_numbered_and_kept_in_column_order() {
        let (_dir, store) = store().await;
        let (board, _) = store
            .write(1, |tx| {
                let dev = bot("developer");
                create(tx, &new("Export CSV", Column::Ready, Some(&dev)), &Who::You)?;
                make(tx, "Rotate keys", Column::Backlog)?;
                make(tx, "Audit cookies", Column::Backlog)?;
                let elsewhere = NewCard {
                    project: "admin",
                    ..new("Elsewhere", Column::Backlog, None)
                };
                create(tx, &elsewhere, &Who::You)?;
                on_board(tx.conn(), "shop")
            })
            .await
            .unwrap();
        let shown: Vec<(i64, Column)> = board.iter().map(|c| (c.number, c.column)).collect();
        assert_eq!(
            shown,
            [
                (2, Column::Backlog),
                (3, Column::Backlog),
                (1, Column::Ready)
            ]
        );
        assert_eq!(board[2].assignee, Some(bot("developer")));
        assert_eq!(board[2].version, 1);
    }

    #[tokio::test]
    async fn a_change_names_the_version_it_was_made_from() {
        let (_dir, store) = store().await;
        let (n, _) = store
            .write(1, |tx| make(tx, "Export CSV", Column::Backlog))
            .await
            .unwrap();
        let (edited, events) = store
            .write(2, move |tx| {
                let change = Edit {
                    title: Some("Export orders as CSV".into()),
                    assignee: Some(Set::To(bot("qa"))),
                    due: Some(Set::To(board::parse_due("2026-12-24").unwrap())),
                    ..Edit::default()
                };
                edit(tx, n, 1, &change, By::You)
            })
            .await
            .unwrap();
        assert_eq!(
            (edited.title.as_str(), edited.assignee, edited.version),
            ("Export orders as CSV", Some(bot("qa")), 2)
        );
        assert_eq!(edited.due.map(|d| d.to_string()), Some("2026-12-24".into()));
        assert_eq!(events[0].kind, "card.changed");
        assert_eq!(
            events[0].data["changed"],
            json!(["title", "assignee", "due"])
        );
        // Made from version 1, which is gone: refused, nothing changes.
        let stale = store
            .write(3, move |tx| move_to(tx, n, 1, Column::Ready, By::You))
            .await;
        assert!(matches!(stale, Err(StoreError::Conflict(_))), "{stale:?}");
        let (moved, events) = store
            .write(4, move |tx| move_to(tx, n, 2, Column::Ready, By::You))
            .await
            .unwrap();
        assert_eq!((moved.column, moved.version), (Column::Ready, 3));
        assert_eq!(
            (
                events[0].data["from"].as_str(),
                events[0].data["to"].as_str()
            ),
            (Some("backlog"), Some("ready"))
        );
    }

    /// Your own request's run makes a card in Ready, only assigned to a
    /// bot, by that run, waiting for nothing (ADR 15); the bot's other
    /// ways in stay refused (below).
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

    #[tokio::test]
    async fn a_bot_never_puts_a_card_in_ready_or_changes_one_there() {
        let (_dir, store) = store().await;
        let ((backlog, ready), _) = store
            .write(1, |tx| {
                let backlog = make(tx, "Export CSV", Column::Backlog)?;
                let ready = make(tx, "Rotate keys", Column::Ready)?;
                Ok((backlog, ready))
            })
            .await
            .unwrap();
        let refused = [
            store
                .write(2, |tx| {
                    create(tx, &new("Mine", Column::Ready, None), &bot("qa")).map(|_| ())
                })
                .await,
            store
                .write(2, move |tx| {
                    by_bot("qa", |by| move_to(tx, backlog, 1, Column::Ready, by)).map(|_| ())
                })
                .await,
            store
                .write(2, move |tx| {
                    move_to(tx, backlog, 1, Column::Ready, By::Forge).map(|_| ())
                })
                .await,
        ];
        for (i, refused) in refused.into_iter().enumerate() {
            assert!(
                matches!(refused, Err(StoreError::Conflict(_))),
                "{i}: {refused:?}"
            );
        }
        let work = [
            Edit {
                title: Some("Something else".into()),
                ..Edit::default()
            },
            Edit {
                description: Some("Do this instead".into()),
                ..Edit::default()
            },
            Edit {
                assignee: Some(Set::To(bot("developer"))),
                ..Edit::default()
            },
            Edit {
                blocked_by: Some(vec![backlog]),
                ..Edit::default()
            },
            Edit {
                workflow: Some(Set::To("build-feature".into())),
                ..Edit::default()
            },
        ];
        for change in work {
            let shown = format!("{change:?}");
            let refused = store
                .write(3, move |tx| {
                    by_bot("qa", |by| edit(tx, ready, 1, &change, by))
                })
                .await;
            assert!(
                matches!(refused, Err(StoreError::Conflict(_))),
                "{shown}: {refused:?}"
            );
        }
        // What doesn't change the work, and moving it out, are a bot's to do.
        let (card, _) = store
            .write(4, move |tx| {
                let change = Edit {
                    priority: Some(Priority::High),
                    labels: Some(vec!["security".into()]),
                    ..Edit::default()
                };
                let card = by_bot("qa", |by| edit(tx, ready, 1, &change, by))?;
                by_bot("qa", |by| {
                    move_to(tx, ready, card.version, Column::Backlog, by)
                })
            })
            .await
            .unwrap();
        assert_eq!(
            (card.column, card.priority),
            (Column::Backlog, Priority::High)
        );
        let (unchanged, _) = store
            .write(5, move |tx| found(tx.conn(), backlog))
            .await
            .unwrap();
        assert_eq!((unchanged.column, unchanged.version), (Column::Backlog, 1));
    }

    #[tokio::test]
    async fn blockers_exist_on_the_same_board_and_never_go_round() {
        let (_dir, store) = store().await;
        let ((a, b, elsewhere), _) = store
            .write(1, |tx| {
                let a = make(tx, "Export CSV", Column::Backlog)?;
                let b = create(
                    tx,
                    &NewCard {
                        blocked_by: &[a],
                        ..new("Export button", Column::Backlog, None)
                    },
                    &Who::You,
                )?
                .number;
                let elsewhere = create(
                    tx,
                    &NewCard {
                        project: "admin",
                        ..new("Elsewhere", Column::Backlog, None)
                    },
                    &Who::You,
                )?
                .number;
                Ok((a, b, elsewhere))
            })
            .await
            .unwrap();
        // a waiting for itself, for b (which waits for a), for nothing
        // there, for a card on another board.
        for blocked_by in [vec![a], vec![b], vec![99], vec![elsewhere]] {
            let shown = format!("{blocked_by:?}");
            let refused = store
                .write(2, move |tx| {
                    let change = Edit {
                        blocked_by: Some(blocked_by),
                        ..Edit::default()
                    };
                    edit(tx, a, 1, &change, By::You)
                })
                .await;
            assert!(refused.is_err(), "{shown}: {refused:?}");
        }
    }
    /// Sent and Follow up both act as `review`, Customer and Closed as
    /// `done` (ADR 39): a move between them is a change to the card, and
    /// nothing it starts or releases.
    #[tokio::test]
    async fn a_card_moves_between_columns_that_act_the_same() {
        let at = |acts_as, id: &str| Spot::new(acts_as, ColumnId::new(id).ok());
        let (_dir, store) = store().await;
        let ((places, started), events) = store
            .write(1, move |tx| {
                let sent = ColumnId::new("sent").unwrap();
                let new_card = NewCard {
                    column_id: Some(&sent),
                    ..new("Ask them", Column::Review, None)
                };
                let card = create(tx, &new_card, &Who::You)?;
                let dev = bot("developer");
                let waits = NewCard {
                    blocked_by: &[card.number],
                    ..new("Then this", Column::Ready, Some(&dev))
                };
                create(tx, &waits, &Who::You)?;
                let mut places = vec![card.spot()];
                let mut started = Vec::new();
                let mut last = card;
                for to in [
                    at(Column::Review, "follow-up"),
                    // Where it is already: nothing changes.
                    at(Column::Review, "follow-up"),
                    at(Column::Done, "customer"),
                    at(Column::Done, "closed"),
                    // One of the five has no id of its own.
                    Column::Review.into(),
                ] {
                    let card = move_to(tx, last.number, last.version, to, By::You)?;
                    let starts = starting(tx.conn(), Some(&last), &card)?;
                    started.push(
                        starts
                            .into_iter()
                            .map(|(c, _)| c.number)
                            .collect::<Vec<_>>(),
                    );
                    places.push(card.spot());
                    last = card;
                }
                Ok((places, started))
            })
            .await
            .unwrap();
        assert_eq!(
            places,
            [
                at(Column::Review, "sent"),
                at(Column::Review, "follow-up"),
                at(Column::Review, "follow-up"),
                at(Column::Done, "customer"),
                at(Column::Done, "closed"),
                Column::Review.into(),
            ]
        );
        let none = Vec::<i64>::new;
        assert_eq!(started, [none(), none(), vec![2], none(), none()]);
        let moves: Vec<_> = events
            .iter()
            .filter(|e| e.kind == "card.moved")
            .map(|e| {
                let data = &e.data;
                json!([data["from"], data["from_id"], data["to"], data["to_id"]])
            })
            .collect();
        assert_eq!(
            moves,
            [
                json!(["review", "sent", "review", "follow-up"]),
                json!(["review", "follow-up", "done", "customer"]),
                json!(["done", "customer", "done", "closed"]),
                json!(["done", "closed", "review", null]),
            ]
        );
        assert_eq!(
            (&events[0].data["column"], &events[0].data["column_id"]),
            (&json!("review"), &json!("sent"))
        );
    }

    /// A column's own id is no way past what the column acts as.
    #[tokio::test]
    async fn a_bot_never_puts_a_card_in_ready_by_that_columns_own_name() {
        let draft_it = || ColumnId::new("draft-it").unwrap();
        let (_dir, store) = store().await;
        let (n, _) = store
            .write(1, |tx| make(tx, "Ask them", Column::Backlog))
            .await
            .unwrap();
        let moved = store
            .write(2, move |tx| {
                let to = Spot::new(Column::Ready, Some(draft_it()));
                by_bot("qa", |by| move_to(tx, n, 1, to, by)).map(|_| ())
            })
            .await;
        let made = store
            .write(2, move |tx| {
                let card = NewCard {
                    column_id: Some(&draft_it()),
                    ..new("Mine", Column::Ready, None)
                };
                create(tx, &card, &bot("qa")).map(|_| ())
            })
            .await;
        for refused in [moved, made] {
            assert!(
                matches!(refused, Err(StoreError::Conflict(_))),
                "{refused:?}"
            );
        }
    }
}
