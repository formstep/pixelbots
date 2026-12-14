//! Chat messages, in channel order. Posting one appends `message.posted`.

use crate::{Result, StoreError, Tx, channels};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Message {
    /// Position in the factory's message order; also the history cursor.
    pub seq: i64,
    pub id: String,
    pub channel: String,
    /// `you`, `forge` or a bot id.
    pub author: String,
    /// `you`, `bot`, `forge` or `shell`.
    pub author_kind: String,
    /// `you`, `factory`, `bot` or `external` (spec §16.1).
    pub trust: String,
    pub text: String,
    pub run_id: Option<String>,
    pub ts_ms: i64,
    /// `all` (everyone, bots included), or `humans` for your shell output
    /// not yet shared with bots (spec §6.2, §6.5).
    pub visibility: String,
}

#[derive(Debug, Clone, Copy)]
pub struct NewMessage<'a> {
    pub id: &'a str,
    pub channel: &'a str,
    pub author: &'a str,
    pub author_kind: &'a str,
    pub trust: &'a str,
    pub text: &'a str,
    pub run_id: Option<&'a str>,
    pub visibility: &'a str,
}

/// Seen by everyone, bots included.
pub const VISIBLE: &str = "all";
/// Hidden from bots until you share it: your shell output (spec §6.5).
pub const HUMANS_ONLY: &str = "humans";

const COLUMNS: &str =
    "seq, id, channel, author, author_kind, trust, text, run_id, created_at, visibility";

fn from_row(r: &Row<'_>) -> rusqlite::Result<Message> {
    Ok(Message {
        seq: r.get(0)?,
        id: r.get(1)?,
        channel: r.get(2)?,
        author: r.get(3)?,
        author_kind: r.get(4)?,
        trust: r.get(5)?,
        text: r.get(6)?,
        run_id: r.get(7)?,
        ts_ms: r.get(8)?,
        visibility: r.get(9)?,
    })
}

pub fn insert(tx: &mut Tx<'_>, m: NewMessage<'_>) -> Result<Message> {
    if !channels::exists(tx.conn(), m.channel)? {
        return Err(StoreError::NotFound(format!(
            "there's no #{} channel",
            m.channel
        )));
    }
    tx.conn().execute(
        "INSERT INTO messages
             (id, channel, author, author_kind, trust, text, run_id, created_at, visibility)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            m.id,
            m.channel,
            m.author,
            m.author_kind,
            m.trust,
            m.text,
            m.run_id,
            tx.now_ms(),
            m.visibility
        ],
    )?;
    let message = Message {
        seq: tx.conn().last_insert_rowid(),
        id: m.id.into(),
        channel: m.channel.into(),
        author: m.author.into(),
        author_kind: m.author_kind.into(),
        trust: m.trust.into(),
        text: m.text.into(),
        run_id: m.run_id.map(Into::into),
        ts_ms: tx.now_ms(),
        visibility: m.visibility.into(),
    };
    let data = serde_json::to_value(&message).unwrap_or_default();
    tx.event("message.posted", &format!("channel:{}", m.channel), data)?;
    Ok(message)
}

/// The `limit` newest messages in a channel before `before`, oldest first.
pub fn history(
    conn: &Connection,
    channel: &str,
    before: Option<i64>,
    limit: u32,
) -> Result<Vec<Message>> {
    let mut st = conn.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM messages WHERE channel = ?1 AND seq < ?2 ORDER BY seq DESC LIMIT ?3"
    ))?;
    let rows = st.query_map(
        params![channel, before.unwrap_or(i64::MAX), limit],
        from_row,
    )?;
    let mut out: Vec<Message> = rows.collect::<rusqlite::Result<_>>()?;
    out.reverse();
    Ok(out)
}

/// What a bot may see of a channel: its `limit` newest messages that
/// aren't hidden from bots, oldest first.
pub fn for_bots(conn: &Connection, channel: &str, limit: u32) -> Result<Vec<Message>> {
    let mut st = conn.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM messages WHERE channel = ?1 AND visibility = 'all'
         ORDER BY seq DESC LIMIT ?2"
    ))?;
    let rows = st.query_map(params![channel, limit], from_row)?;
    let mut out: Vec<Message> = rows.collect::<rusqlite::Result<_>>()?;
    out.reverse();
    Ok(out)
}

/// Share a message that was hidden from bots with the channel's bots.
pub fn share(tx: &mut Tx<'_>, id: &str) -> Result<Message> {
    let changed = tx.conn().execute(
        "UPDATE messages SET visibility = 'all' WHERE id = ?1 AND visibility = 'humans'",
        [id],
    )?;
    let message =
        get(tx.conn(), id)?.ok_or_else(|| StoreError::NotFound(format!("no message {id}")))?;
    if changed == 0 {
        return Err(StoreError::Conflict("the message is already shared".into()));
    }
    let data = serde_json::to_value(&message).unwrap_or_default();
    tx.event(
        "message.shared",
        &format!("channel:{}", message.channel),
        data,
    )?;
    Ok(message)
}

pub fn get(conn: &Connection, id: &str) -> Result<Option<Message>> {
    Ok(conn
        .query_row(
            &format!("SELECT {COLUMNS} FROM messages WHERE id = ?1"),
            [id],
            from_row,
        )
        .optional()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::store;

    fn post<'a>(id: &'a str, channel: &'a str, text: &'a str) -> NewMessage<'a> {
        NewMessage {
            id,
            channel,
            author: "you",
            author_kind: "you",
            trust: "you",
            text,
            run_id: None,
            visibility: VISIBLE,
        }
    }

    #[tokio::test]
    async fn shell_output_is_hidden_from_bots_until_shared() {
        let (_dir, store) = store().await;
        store
            .write(1, |tx| {
                insert(tx, post("a", "all", "hello"))?;
                insert(
                    tx,
                    NewMessage {
                        author_kind: "shell",
                        visibility: HUMANS_ONLY,
                        ..post("b", "all", "$ ls\nsecret-plans.txt")
                    },
                )
            })
            .await
            .unwrap();
        let seen = |store: &crate::Store| {
            let store = store.clone();
            async move {
                store
                    .read(|c| for_bots(c, "all", 10))
                    .await
                    .unwrap()
                    .into_iter()
                    .map(|m| m.id)
                    .collect::<Vec<_>>()
            }
        };
        assert_eq!(seen(&store).await, ["a"], "bots don't see shell output");
        let history = store.read(|c| history(c, "all", None, 10)).await.unwrap();
        assert_eq!(history.len(), 2, "you do");
        let (shared, events) = store.write(2, |tx| share(tx, "b")).await.unwrap();
        assert_eq!(shared.visibility, VISIBLE);
        assert_eq!(events.last().unwrap().kind, "message.shared");
        assert_eq!(seen(&store).await, ["a", "b"]);
        store
            .write(3, |tx| share(tx, "b"))
            .await
            .expect_err("already shared");
        store
            .write(3, |tx| share(tx, "zzz"))
            .await
            .expect_err("no such message");
    }

    #[tokio::test]
    async fn history_pages_backwards_and_reads_oldest_first() {
        let (_dir, store) = store().await;
        for i in 0..5 {
            store
                .write(10 + i, move |tx| {
                    let (id, text) = (format!("m{i}"), format!("hello {i}"));
                    insert(tx, post(&id, "all", &text))
                })
                .await
                .unwrap();
        }
        let newest = store.read(|c| history(c, "all", None, 3)).await.unwrap();
        let texts: Vec<_> = newest.iter().map(|m| m.text.as_str()).collect();
        assert_eq!(texts, ["hello 2", "hello 3", "hello 4"]);

        let cursor = newest[0].seq;
        let older = store
            .read(move |c| history(c, "all", Some(cursor), 10))
            .await
            .unwrap();
        assert_eq!(older.len(), 2);
    }

    #[tokio::test]
    async fn posting_to_a_missing_channel_is_not_found() {
        let (_dir, store) = store().await;
        let err = store
            .write(1, |tx| insert(tx, post("x", "nope", "hi")))
            .await
            .unwrap_err();
        assert!(matches!(err, StoreError::NotFound(_)), "{err}");
    }
}
