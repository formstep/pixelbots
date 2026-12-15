//! The board's cards and their comments (spec §10.1).
//!
//! Every change is an event on the card's subject `card:<n>`
//! (`card.created`, `card.changed`, `card.moved`, `card.commented`), and
//! those events are its activity.
//!
//! A change names the version it was made from: a card changed since is
//! refused, so two edits never silently overwrite each other. Every change
//! also passes [`board::check_change`] here, the one place cards are
//! written, so no caller can put a card in Ready for a bot.

use crate::{Result, StoreError, Tx, counters, unknown};
use forge_core::board::{self, Change, Column, Due, Priority, Who};
use forge_core::chat::Trust;
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde_json::json;

/// A card as kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    pub number: i64,
    /// The project's id; `None` for the factory's own board.
    pub project: Option<String>,
    pub column: Column,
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
}

/// A card to make.
#[derive(Debug, Clone, Copy)]
pub struct NewCard<'a> {
    pub project: Option<&'a str>,
    pub column: Column,
    pub title: &'a str,
    pub description: &'a str,
    pub priority: Priority,
    pub labels: &'a [String],
    pub assignee: Option<&'a Who>,
    pub due: Option<Due>,
    pub blocked_by: &'a [i64],
}

/// A new value for a field that may be empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Set<T> {
    Clear,
    To(T),
}

impl<T: Clone> Set<T> {
    fn applied(edit: Option<&Self>, current: Option<&T>) -> Option<T> {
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
}

/// A comment on a card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comment {
    pub id: i64,
    pub card: i64,
    pub author: Who,
    pub body: String,
    pub trust: Trust,
    pub created_at: i64,
}

const COLUMNS: &str = "number, project, column_key, title, description, priority, labels, \
    assignee, blocked_by, version, created_by, created_at, updated_at, due";

fn who(text: &str) -> rusqlite::Result<Who> {
    Who::parse(text).ok_or_else(|| unknown("actor", text))
}

fn json<T: serde::de::DeserializeOwned>(r: &Row<'_>, at: usize) -> rusqlite::Result<T> {
    let text: String = r.get(at)?;
    serde_json::from_str(&text).map_err(|e| unknown("list", &format!("{text}: {e}")))
}

fn from_row(r: &Row<'_>) -> rusqlite::Result<Card> {
    let column: String = r.get(2)?;
    let priority: String = r.get(5)?;
    let assignee: Option<String> = r.get(7)?;
    let created_by: String = r.get(10)?;
    let due: Option<String> = r.get(13)?;
    Ok(Card {
        number: r.get(0)?,
        project: r.get(1)?,
        column: Column::parse(&column).ok_or_else(|| unknown("column", &column))?,
        title: r.get(3)?,
        description: r.get(4)?,
        priority: Priority::parse(&priority).ok_or_else(|| unknown("priority", &priority))?,
        labels: json(r, 6)?,
        assignee: assignee.as_deref().map(who).transpose()?,
        due: due
            .map(|d| board::parse_due(&d).ok_or_else(|| unknown("due date", &d)))
            .transpose()?,
        blocked_by: json(r, 8)?,
        version: r.get(9)?,
        created_by: who(&created_by)?,
        created_at: r.get(11)?,
        updated_at: r.get(12)?,
    })
}

/// The rank after the last card of a column.
fn end_of(conn: &Connection, project: Option<&str>, column: Column) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COALESCE(MAX(rank), 0) + 1 FROM cards
         WHERE project IS ?1 AND column_key = ?2",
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
    project: Option<&str>,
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
        if blocked_by.contains(&other) && found.project.as_deref() != project {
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
    check_blockers(tx.conn(), None, c.project, c.blocked_by)?;
    let number = counters::next(tx, "card")?;
    let rank = end_of(tx.conn(), c.project, c.column)?;
    let now = tx.now_ms();
    tx.conn().execute(
        "INSERT INTO cards (number, project, column_key, rank, title, description, priority,
             labels, assignee, blocked_by, version, created_by, created_at, updated_at, due)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 1, ?11, ?12, ?12, ?13)",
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
        ],
    )?;
    tx.event(
        "card.created",
        &subject(number),
        json!({
            "number": number,
            "title": c.title,
            "column": c.column.as_str(),
            "assignee": c.assignee.map(Who::to_text),
            "by": by.to_text(),
        }),
    )?;
    found(tx.conn(), number)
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

/// The cards of a project's board (the factory's with `None`), column by
/// column, each in its order.
pub fn on_board(conn: &Connection, project: Option<&str>) -> Result<Vec<Card>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLUMNS} FROM cards WHERE project IS ?1 ORDER BY rank, number"
    ))?;
    let mut cards = stmt
        .query_map(params![project], from_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    cards.sort_by_key(|c| Column::ALL.iter().position(|col| *col == c.column));
    Ok(cards)
}

/// The cards that start their bot now (spec §10.1): in Ready, with a bot
/// responsible and every card they wait for done. Oldest first.
pub fn ready_to_start(conn: &Connection) -> Result<Vec<Card>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLUMNS} FROM cards WHERE column_key = ?1 ORDER BY number"
    ))?;
    let ready = stmt
        .query_map([Column::Ready.as_str()], from_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut starting = Vec::new();
    for card in ready {
        let mut done = true;
        for &other in &card.blocked_by {
            done &= get(conn, other)?.is_some_and(|c| c.column == Column::Done);
        }
        if board::starts(card.column, card.assignee.as_ref(), done).is_some() {
            starting.push(card);
        }
    }
    Ok(starting)
}

/// Whether an edit gives a field a new value.
fn differs<T: PartialEq>(new: Option<&T>, old: &T) -> bool {
    new.is_some_and(|new| new != old)
}

/// Change a card's fields, if it's still at `version`.
pub fn edit(tx: &mut Tx<'_>, number: i64, version: i64, e: &Edit, by: &Who) -> Result<Card> {
    let card = current(tx.conn(), number, version)?;
    let assignee = Set::applied(e.assignee.as_ref(), card.assignee.as_ref());
    let due = Set::applied(e.due.as_ref(), card.due.as_ref());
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
    ]
    .into_iter()
    .filter_map(|(field, changed)| changed.then_some(field))
    .collect();
    if changed.is_empty() {
        return Ok(card);
    }
    let defines_work = title || description || blocked_by || assignee != card.assignee;
    check(
        by,
        Change::Edit {
            column: card.column,
            defines_work,
        },
    )?;
    if let Some(blocked_by) = &e.blocked_by {
        check_blockers(tx.conn(), Some(number), card.project.as_deref(), blocked_by)?;
    }
    tx.conn().execute(
        "UPDATE cards SET title = ?2, description = ?3, priority = ?4, labels = ?5,
             assignee = ?6, blocked_by = ?7, due = ?8, version = version + 1, updated_at = ?9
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
        ],
    )?;
    tx.event(
        "card.changed",
        &subject(number),
        json!({
            "number": number,
            "changed": changed,
            "assignee": assignee.as_ref().map(Who::to_text),
            "by": by.to_text(),
        }),
    )?;
    found(tx.conn(), number)
}

/// Move a card to the end of a column, if it's still at `version`.
pub fn move_to(
    tx: &mut Tx<'_>,
    number: i64,
    version: i64,
    column: Column,
    by: &Who,
) -> Result<Card> {
    let card = current(tx.conn(), number, version)?;
    if card.column == column {
        return Ok(card);
    }
    check(
        by,
        Change::Move {
            from: card.column,
            to: column,
        },
    )?;
    let rank = end_of(tx.conn(), card.project.as_deref(), column)?;
    tx.conn().execute(
        "UPDATE cards SET column_key = ?2, rank = ?3, version = version + 1, updated_at = ?4
         WHERE number = ?1",
        params![number, column.as_str(), rank, tx.now_ms()],
    )?;
    tx.event(
        "card.moved",
        &subject(number),
        json!({
            "number": number,
            "from": card.column.as_str(),
            "to": column.as_str(),
            "by": by.to_text(),
        }),
    )?;
    found(tx.conn(), number)
}

pub fn comment(
    tx: &mut Tx<'_>,
    number: i64,
    author: &Who,
    body: &str,
    trust: Trust,
) -> Result<Comment> {
    found(tx.conn(), number)?;
    let now = tx.now_ms();
    tx.conn().execute(
        "INSERT INTO card_comments (card, author, body, trust, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![number, author.to_text(), body, trust.as_str(), now],
    )?;
    let id = tx.conn().last_insert_rowid();
    tx.event(
        "card.commented",
        &subject(number),
        json!({ "number": number, "comment": id, "by": author.to_text() }),
    )?;
    Ok(Comment {
        id,
        card: number,
        author: author.clone(),
        body: body.to_string(),
        trust,
        created_at: now,
    })
}

/// A card's comments, oldest first.
pub fn comments(conn: &Connection, number: i64) -> Result<Vec<Comment>> {
    let mut stmt = conn.prepare(
        "SELECT id, card, author, body, trust, created_at FROM card_comments
         WHERE card = ?1 ORDER BY id",
    )?;
    let rows = stmt.query_map([number], |r| {
        let author: String = r.get(2)?;
        let trust: String = r.get(4)?;
        Ok(Comment {
            id: r.get(0)?,
            card: r.get(1)?,
            author: who(&author)?,
            body: r.get(3)?,
            trust: Trust::parse(&trust).ok_or_else(|| unknown("trust", &trust))?,
            created_at: r.get(5)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::store;
    use forge_core::Slug;

    fn bot(id: &str) -> Who {
        Who::Bot(Slug::new(id).unwrap())
    }

    fn new<'a>(title: &'a str, column: Column, assignee: Option<&'a Who>) -> NewCard<'a> {
        NewCard {
            project: Some("shop"),
            column,
            title,
            description: "",
            priority: Priority::Normal,
            labels: &[],
            assignee,
            due: None,
            blocked_by: &[],
        }
    }

    fn make(tx: &mut Tx<'_>, title: &str, column: Column) -> Result<i64> {
        Ok(create(tx, &new(title, column, None), &Who::You)?.number)
    }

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
                    project: None,
                    ..new("Elsewhere", Column::Backlog, None)
                };
                create(tx, &elsewhere, &Who::You)?;
                on_board(tx.conn(), Some("shop"))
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
                edit(tx, n, 1, &change, &Who::You)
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
            .write(3, move |tx| move_to(tx, n, 1, Column::Ready, &Who::You))
            .await;
        assert!(matches!(stale, Err(StoreError::Conflict(_))), "{stale:?}");
        let (moved, events) = store
            .write(4, move |tx| move_to(tx, n, 2, Column::Ready, &Who::You))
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
                    move_to(tx, backlog, 1, Column::Ready, &bot("qa")).map(|_| ())
                })
                .await,
            store
                .write(2, move |tx| {
                    move_to(tx, backlog, 1, Column::Ready, &Who::Forge).map(|_| ())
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
        ];
        for change in work {
            let shown = format!("{change:?}");
            let refused = store
                .write(3, move |tx| edit(tx, ready, 1, &change, &bot("qa")))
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
                let card = edit(tx, ready, 1, &change, &bot("qa"))?;
                move_to(tx, ready, card.version, Column::Backlog, &bot("qa"))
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
                        project: Some("admin"),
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
                    edit(tx, a, 1, &change, &Who::You)
                })
                .await;
            assert!(refused.is_err(), "{shown}: {refused:?}");
        }
    }

    #[tokio::test]
    async fn a_card_in_ready_starts_once_what_it_waits_for_is_done() {
        let (_dir, store) = store().await;
        let ((first, second, _), _) = store
            .write(1, |tx| {
                let dev = bot("developer");
                let first = create(tx, &new("Endpoint", Column::Ready, Some(&dev)), &Who::You)?;
                let second = create(
                    tx,
                    &NewCard {
                        blocked_by: &[first.number],
                        ..new("Docs", Column::Ready, Some(&dev))
                    },
                    &Who::You,
                )?;
                let yours = create(tx, &new("Yours", Column::Ready, Some(&Who::You)), &Who::You)?;
                make(tx, "Nobody's", Column::Ready)?;
                Ok((first.number, second.number, yours.number))
            })
            .await
            .unwrap();
        let numbers = |cards: Vec<Card>| cards.iter().map(|c| c.number).collect::<Vec<_>>();
        let (starting, _) = store
            .write(2, |tx| ready_to_start(tx.conn()))
            .await
            .unwrap();
        assert_eq!(numbers(starting), [first]);
        let (starting, _) = store
            .write(3, move |tx| {
                let card = move_to(tx, first, 1, Column::InProgress, &Who::Forge)?;
                move_to(tx, first, card.version, Column::Done, &bot("developer"))?;
                ready_to_start(tx.conn())
            })
            .await
            .unwrap();
        assert_eq!(numbers(starting), [second]);
    }

    #[tokio::test]
    async fn comments_keep_who_wrote_them_and_how_far_they_are_trusted() {
        let (_dir, store) = store().await;
        let (n, _) = store
            .write(1, |tx| make(tx, "Export CSV", Column::Backlog))
            .await
            .unwrap();
        let (listed, _) = store
            .write(2, move |tx| {
                comment(tx, n, &Who::You, "@qa test it", Trust::You)?;
                comment(tx, n, &bot("qa"), "On it.", Trust::Bot)?;
                comments(tx.conn(), n)
            })
            .await
            .unwrap();
        let shown: Vec<(&str, &str, Trust)> = listed
            .iter()
            .map(|c| (c.author.name(), c.body.as_str(), c.trust))
            .collect();
        assert_eq!(
            shown,
            [
                ("you", "@qa test it", Trust::You),
                ("qa", "On it.", Trust::Bot)
            ]
        );
        let missing = store
            .write(3, |tx| comment(tx, 99, &Who::You, "x", Trust::You))
            .await;
        assert!(matches!(missing, Err(StoreError::NotFound(_))));
    }
}
