//! The places that have a history in this database: channels, bot chats and
//! cards. A channel's definition lives in the factory's `channels.toml`;
//! this table only records that the place exists.

use crate::{Result, Tx};
use forge_core::chat::Place;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::json;

/// Make sure a channel exists; returns true if it was created.
/// `source` is `factory`, `bot` (a bot chat) or `custom`.
pub fn ensure(tx: &mut Tx<'_>, name: &str, source: &str) -> Result<bool> {
    ensure_in(tx, name, source, None)
}

/// [`ensure`], by the factory load whose new snapshot is `loaded`, if
/// one: its `channel.created` names that snapshot, so a client knows the
/// `factory.loaded` of the same write announces the channel too.
pub fn ensure_in(tx: &mut Tx<'_>, name: &str, source: &str, loaded: Option<&str>) -> Result<bool> {
    let inserted = tx.conn().execute(
        "INSERT OR IGNORE INTO channels (name, source, created_at) VALUES (?1, ?2, ?3)",
        params![name, source, tx.now_ms()],
    )?;
    if inserted == 1 {
        let mut data = json!({ "name": name, "source": source });
        if let Some(snapshot) = loaded {
            data["snapshot"] = snapshot.into();
        }
        tx.event("channel.created", &format!("channel:{name}"), data)?;
    }
    Ok(inserted == 1)
}

/// Card `number` is a place to write in, from when it's made. No event says
/// so: the card's own does, and a card is no channel in anyone's list.
pub(crate) fn of_card(tx: &Tx<'_>, number: i64) -> Result<()> {
    tx.conn().execute(
        "INSERT INTO channels (name, source, created_at) VALUES (?1, 'card', ?2)",
        params![Place::Card(number).to_string(), tx.now_ms()],
    )?;
    Ok(())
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
    async fn a_channel_names_the_load_that_made_it_and_only_once() {
        let (_dir, store) = store().await;
        let (made, told) = store
            .write(1, |tx| {
                Ok([
                    ensure(tx, "ops", "factory")?,
                    ensure_in(tx, "launch", "factory", Some("ab12"))?,
                    ensure_in(tx, "ops", "factory", Some("cd34"))?,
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
                    "channel:ops".to_string(),
                    json!({ "name": "ops", "source": "factory" })
                ),
                (
                    "channel:launch".to_string(),
                    json!({ "name": "launch", "source": "factory", "snapshot": "ab12" })
                ),
            ]
        );
    }
}
