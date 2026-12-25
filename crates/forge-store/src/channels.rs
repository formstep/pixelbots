//! The places that have a history in this database (ADR 46): `#all`,
//! projects, bot chats and cards, each by the name that messages and runs
//! keep in their `channel`.
//!
//! A row says that something may be stored under the name, and no more: a
//! channel of before keeps its row and its messages, and nobody writes
//! there until a project is made under its name. Whether there is such a
//! project is [`crate::projects::Projects::chat`]'s.

use crate::{Result, Tx};
use forge_core::chat::Place;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::json;

/// Make sure `#all` or a bot chat exists; returns true if it was created.
/// `source` is `factory` or `bot` (a bot chat).
pub fn ensure(tx: &mut Tx<'_>, name: &str, source: &str) -> Result<bool> {
    ensure_in(tx, name, source, None)
}

/// [`ensure`], by the factory load whose new snapshot is `loaded`, if
/// one: its `channel.created` names that snapshot, so a client knows the
/// `factory.loaded` of the same write announces the chat too.
pub fn ensure_in(tx: &mut Tx<'_>, name: &str, source: &str, loaded: Option<&str>) -> Result<bool> {
    let made = insert(tx, name, source)?;
    if made {
        let mut data = json!({ "name": name, "source": source });
        if let Some(snapshot) = loaded {
            data["snapshot"] = snapshot.into();
        }
        tx.event("channel.created", &format!("channel:{name}"), data)?;
    }
    Ok(made)
}

/// Card `number` is a place to write in, from when it's made. No event says
/// so: the card's own does.
pub(crate) fn of_card(tx: &Tx<'_>, number: i64) -> Result<()> {
    insert(tx, &Place::Card(number).to_string(), "card").map(drop)
}

/// Project `name` is a place to write in, from when it's made, as its own
/// event says. One made under the name of a channel of before has its
/// messages.
pub(crate) fn of_project(tx: &Tx<'_>, name: &str) -> Result<()> {
    insert(tx, name, "project").map(drop)
}

/// Whether the row is new.
fn insert(tx: &Tx<'_>, name: &str, source: &str) -> Result<bool> {
    let inserted = tx.conn().execute(
        "INSERT OR IGNORE INTO channels (name, source, created_at) VALUES (?1, ?2, ?3)",
        params![name, source, tx.now_ms()],
    )?;
    Ok(inserted == 1)
}

pub fn exists(conn: &Connection, name: &str) -> Result<bool> {
    let found = conn
        .query_row("SELECT 1 FROM channels WHERE name = ?1", [name], |_| Ok(()))
        .optional()?;
    Ok(found.is_some())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::store;

    #[tokio::test]
    async fn a_bots_chat_names_the_load_that_made_it_and_only_once() {
        let (_dir, store) = store().await;
        let (made, told) = store
            .write(1, |tx| {
                Ok([
                    ensure(tx, "@ops", "bot")?,
                    ensure_in(tx, "@qa", "bot", Some("ab12"))?,
                    ensure_in(tx, "@ops", "bot", Some("cd34"))?,
                ])
            })
            .await
            .unwrap();
        assert_eq!(made, [true, true, false]);
        let told: Vec<_> = told.into_iter().map(|e| (e.subject, e.data)).collect();
        assert_eq!(
            told,
            [
                (
                    "channel:@ops".to_string(),
                    json!({ "name": "@ops", "source": "bot" })
                ),
                (
                    "channel:@qa".to_string(),
                    json!({ "name": "@qa", "source": "bot", "snapshot": "ab12" })
                ),
            ]
        );
    }
}
