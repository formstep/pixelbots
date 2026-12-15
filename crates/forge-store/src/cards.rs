//! The board's cards and their comments (spec §10.1).
//!
//! Every change is an event on the card's subject `card:<n>`
//! (`card.created`, `card.changed`, `card.moved`, `card.commented`), and
//! those events are its activity.
//!
//! A change names the version it was made from: a card changed since is
//! refused, so two edits never silently overwrite each other.

use crate::{Result, StoreError, Tx, counters, unknown};
use forge_core::board::{Column, Priority, Trust, Who};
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
    pub blocked_by: &'a [i64],
    pub created_by: &'a Who,
}

/// Who a card is to be assigned to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Assignee {
    Nobody,
    To(Who),
}

/// A change to a card's fields; `None` keeps a field as it is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Edit {
    pub title: Option<String>,
    pub description: Option<String>,
    pub priority: Option<Priority>,
    pub labels: Option<Vec<String>>,
    pub assignee: Option<Assignee>,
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
    assignee, blocked_by, version, created_by, created_at, updated_at";

fn who(r: &Row<'_>, at: usize) -> rusqlite::Result<Who> {
    let text: String = r.get(at)?;
    Who::parse(&text).ok_or_else(|| unknown("actor", &text))
}

fn json<T: serde::de::DeserializeOwned>(r: &Row<'_>, at: usize) -> rusqlite::Result<T> {
    let text: String = r.get(at)?;
    serde_json::from_str(&text).map_err(|e| unknown("list", &format!("{text}: {e}")))
}

fn from_row(r: &Row<'_>) -> rusqlite::Result<Card> {
    let column: String = r.get(2)?;
    let priority: String = r.get(5)?;
    let assignee: Option<String> = r.get(7)?;
    Ok(Card {
        number: r.get(0)?,
        project: r.get(1)?,
        column: Column::parse(&column).ok_or_else(|| unknown("column", &column))?,
        title: r.get(3)?,
        description: r.get(4)?,
        priority: Priority::parse(&priority).ok_or_else(|| unknown("priority", &priority))?,
        labels: json(r, 6)?,
        assignee: assignee
            .map(|a| Who::parse(&a).ok_or_else(|| unknown("actor", &a)))
            .transpose()?,
        blocked_by: json(r, 8)?,
        version: r.get(9)?,
        created_by: who(r, 10)?,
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

/// The cards `blocked_by` names must exist, and a card can't wait for
/// itself.
fn check_blockers(conn: &Connection, card: Option<i64>, blocked_by: &[i64]) -> Result<()> {
    for &other in blocked_by {
        if Some(other) == card {
            return Err(StoreError::Conflict(format!(
                "card #{other} can't wait for itself"
            )));
        }
        if get(conn, other)?.is_none() {
            return Err(StoreError::NotFound(format!("there's no card #{other}")));
        }
    }
    Ok(())
}

pub fn create(tx: &mut Tx<'_>, c: &NewCard<'_>) -> Result<Card> {
    check_blockers(tx.conn(), None, c.blocked_by)?;
    let number = counters::next(tx, "card")?;
    let rank = end_of(tx.conn(), c.project, c.column)?;
    let now = tx.now_ms();
    tx.conn().execute(
        "INSERT INTO cards (number, project, column_key, rank, title, description, priority,
             labels, assignee, blocked_by, version, created_by, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 1, ?11, ?12, ?12)",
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
            c.created_by.to_text(),
            now,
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
            "by": c.created_by.to_text(),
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

/// Change a card's fields, if it's still at `version`.
pub fn edit(tx: &mut Tx<'_>, number: i64, version: i64, e: &Edit, by: &Who) -> Result<Card> {
    let card = current(tx.conn(), number, version)?;
    if let Some(blocked_by) = &e.blocked_by {
        check_blockers(tx.conn(), Some(number), blocked_by)?;
    }
    let assignee = match &e.assignee {
        None => card.assignee.clone(),
        Some(Assignee::Nobody) => None,
        Some(Assignee::To(who)) => Some(who.clone()),
    };
    let changed: Vec<&str> = [
        ("title", e.title.as_ref().is_some_and(|t| *t != card.title)),
        (
            "description",
            e.description
                .as_ref()
                .is_some_and(|d| *d != card.description),
        ),
        ("priority", e.priority.is_some_and(|p| p != card.priority)),
        (
            "labels",
            e.labels.as_ref().is_some_and(|l| *l != card.labels),
        ),
        ("assignee", assignee != card.assignee),
        (
            "blocked_by",
            e.blocked_by.as_ref().is_some_and(|b| *b != card.blocked_by),
        ),
    ]
    .into_iter()
    .filter_map(|(field, changed)| changed.then_some(field))
    .collect();
    if changed.is_empty() {
        return Ok(card);
    }
    tx.conn().execute(
        "UPDATE cards SET title = ?2, description = ?3, priority = ?4, labels = ?5,
             assignee = ?6, blocked_by = ?7, version = version + 1, updated_at = ?8
         WHERE number = ?1",
        params![
            number,
            e.title.as_ref().unwrap_or(&card.title),
            e.description.as_ref().unwrap_or(&card.description),
            e.priority.unwrap_or(card.priority).as_str(),
            json!(e.labels.as_ref().unwrap_or(&card.labels)).to_string(),
            assignee.as_ref().map(Who::to_text),
            json!(e.blocked_by.as_ref().unwrap_or(&card.blocked_by)).to_string(),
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
    if get(tx.conn(), number)?.is_none() {
        return Err(StoreError::NotFound(format!("there's no card #{number}")));
    }
    tx.conn().execute(
        "INSERT INTO card_comments (card, author, body, trust, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![number, author.to_text(), body, trust.as_str(), tx.now_ms()],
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
        created_at: tx.now_ms(),
    })
}

/// A card's comments, oldest first.
pub fn comments(conn: &Connection, number: i64) -> Result<Vec<Comment>> {
    let mut stmt = conn.prepare(
        "SELECT id, card, author, body, trust, created_at FROM card_comments
         WHERE card = ?1 ORDER BY id",
    )?;
    let rows = stmt.query_map([number], |r| {
        let trust: String = r.get(4)?;
        Ok(Comment {
            id: r.get(0)?,
            card: r.get(1)?,
            author: who(r, 2)?,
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
            blocked_by: &[],
            created_by: &Who::You,
        }
    }

    #[tokio::test]
    async fn cards_are_numbered_and_kept_in_column_order() {
        let (_dir, store) = store().await;
        let (board, _) = store
            .write(1, |tx| {
                let dev = bot("developer");
                create(tx, &new("Export CSV", Column::Ready, Some(&dev)))?;
                create(tx, &new("Rotate keys", Column::Backlog, None))?;
                create(tx, &new("Audit cookies", Column::Backlog, None))?;
                let elsewhere = NewCard {
                    project: None,
                    ..new("Elsewhere", Column::Backlog, None)
                };
                create(tx, &elsewhere)?;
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
        let (card, _) = store
            .write(1, |tx| {
                create(tx, &new("Export CSV", Column::Backlog, None))
            })
            .await
            .unwrap();
        let n = card.number;
        let (edited, events) = store
            .write(2, move |tx| {
                let change = Edit {
                    title: Some("Export orders as CSV".into()),
                    assignee: Some(Assignee::To(bot("qa"))),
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
        assert_eq!(events[0].kind, "card.changed");
        assert_eq!(events[0].data["changed"], json!(["title", "assignee"]));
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
    async fn blockers_must_exist_and_a_card_never_waits_for_itself() {
        let (_dir, store) = store().await;
        let (card, _) = store
            .write(1, |tx| {
                create(tx, &new("Export CSV", Column::Backlog, None))
            })
            .await
            .unwrap();
        let n = card.number;
        for blocked_by in [vec![n], vec![99]] {
            let refused = store
                .write(2, move |tx| {
                    let change = Edit {
                        blocked_by: Some(blocked_by),
                        ..Edit::default()
                    };
                    edit(tx, n, 1, &change, &Who::You)
                })
                .await;
            assert!(refused.is_err(), "{refused:?}");
        }
    }

    #[tokio::test]
    async fn comments_keep_who_wrote_them_and_how_far_they_are_trusted() {
        let (_dir, store) = store().await;
        let (card, _) = store
            .write(1, |tx| {
                create(tx, &new("Export CSV", Column::Backlog, None))
            })
            .await
            .unwrap();
        let n = card.number;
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
