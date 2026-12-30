//! Changes to a card's fields. Where a card is changes by a move, which
//! isn't here.

use super::{By, Card, check, check_blockers, current, found, subject};
use crate::{Result, Tx, runs};
use forge_core::board::{Change, Due, Priority, Who};
use rusqlite::params;
use serde_json::json;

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
