//! Chat messages, in channel order. Posting one appends `message.posted`.

use crate::{Result, StoreError, Tx, channels, unknown};
use forge_core::approval::Notice;
use forge_core::chat::{Visibility, card_refs};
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
    /// For a bot's reply: its number in its run (0 for the first), as its
    /// streamed pieces carry it.
    pub reply: Option<u32>,
    pub ts_ms: i64,
    pub visibility: Visibility,
    /// For a notice from Forge about an approval: the one it asks or
    /// answers.
    pub approval: Option<Notice>,
    /// Written by a run that had read untrusted content by then (spec
    /// §16.1): a run that reads it is tainted too.
    pub tainted: bool,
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
    pub reply: Option<u32>,
    pub visibility: Visibility,
    pub approval: Option<&'a Notice>,
}

const COLUMNS: &str = "seq, id, channel, author, author_kind, trust, text, run_id, created_at, \
     visibility, approval, reply, tainted";

fn from_row(r: &Row<'_>) -> rusqlite::Result<Message> {
    let visibility: String = r.get(9)?;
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
        visibility: Visibility::parse(&visibility)
            .ok_or_else(|| unknown("visibility", &visibility))?,
        approval: r
            .get::<_, Option<String>>(10)?
            .map(|json| serde_json::from_str(&json).map_err(|_bad| unknown("approval", &json)))
            .transpose()?,
        reply: r.get(11)?,
        tainted: r.get(12)?,
    })
}

pub fn insert(tx: &mut Tx<'_>, m: NewMessage<'_>) -> Result<Message> {
    if !channels::exists(tx.conn(), m.channel)? {
        return Err(StoreError::NotFound(format!(
            "there's no #{} channel",
            m.channel
        )));
    }
    let approval = m
        .approval
        .map(serde_json::to_string)
        .transpose()
        .map_err(|e| StoreError::Corrupt(format!("a notice's approval: {e}")))?;
    // Whether its run is tainted is read here, in the transaction that
    // writes it: what the run had read by then.
    let tainted = match m.run_id {
        Some(run) => tx
            .conn()
            .query_row("SELECT tainted FROM runs WHERE id = ?1", [run], |r| {
                r.get(0)
            })
            .optional()?
            .unwrap_or(false),
        None => false,
    };
    tx.conn().execute(
        "INSERT INTO messages
             (id, channel, author, author_kind, trust, text, run_id, created_at, visibility,
              approval, reply, tainted)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
        params![
            m.id,
            m.channel,
            m.author,
            m.author_kind,
            m.trust,
            m.text,
            m.run_id,
            tx.now_ms(),
            m.visibility.as_str(),
            approval,
            m.reply,
            tainted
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
        reply: m.reply,
        ts_ms: tx.now_ms(),
        visibility: m.visibility,
        approval: m.approval.cloned(),
        tainted,
    };
    let data = serde_json::to_value(&message).unwrap_or_default();
    tx.event("message.posted", &format!("channel:{}", m.channel), data)?;
    mentioned_cards(tx, &message)?;
    Ok(message)
}

/// The cards a message refers to as `#62` (spec §6.2) are told of it: an
/// event on each that names the message, so a card lists where it was
/// talked about. Only what you or a bot wrote for bots to read counts:
/// not forge's notices, which name cards all the time, nor shell output.
/// The event carries ids, never the text.
fn mentioned_cards(tx: &mut Tx<'_>, message: &Message) -> Result<()> {
    let by = match message.author_kind.as_str() {
        "you" => "you".to_string(),
        "bot" => format!("bot:{}", message.author),
        _ => return Ok(()),
    };
    if message.visibility != Visibility::All {
        return Ok(());
    }
    for number in card_refs(&message.text) {
        if crate::cards::get(tx.conn(), number)?.is_none() {
            continue;
        }
        tx.event(
            "card.mentioned",
            &crate::cards::subject(number),
            serde_json::json!({
                "number": number,
                "channel": message.channel,
                "message": message.id,
                "by": by,
            }),
        )?;
    }
    Ok(())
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
        "SELECT {COLUMNS} FROM messages WHERE channel = ?1 AND visibility = ?3
         ORDER BY seq DESC LIMIT ?2"
    ))?;
    let rows = st.query_map(params![channel, limit, Visibility::All.as_str()], from_row)?;
    let mut out: Vec<Message> = rows.collect::<rusqlite::Result<_>>()?;
    out.reverse();
    Ok(out)
}

/// Share a message that was hidden from bots with the channel's bots.
pub fn share(tx: &mut Tx<'_>, id: &str) -> Result<Message> {
    let changed = tx.conn().execute(
        "UPDATE messages SET visibility = ?2 WHERE id = ?1 AND visibility = ?3",
        params![id, Visibility::All.as_str(), Visibility::Humans.as_str()],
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

/// The number of `run`'s last stored reply; its next reply takes the next.
pub fn last_reply(conn: &Connection, run: &str) -> Result<Option<u32>> {
    Ok(conn
        .prepare_cached("SELECT MAX(reply) FROM messages WHERE run_id = ?1")?
        .query_row([run], |r| r.get(0))?)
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
            reply: None,
            visibility: Visibility::All,
            approval: None,
        }
    }

    #[tokio::test]
    async fn a_message_that_names_a_card_is_listed_on_the_card() {
        use crate::cards::{self, NewCard};
        use forge_core::board::{Column, Priority, Who};
        let (_dir, store) = store().await;
        let mentions = store
            .write(1, |tx| {
                let card = cards::create(
                    tx,
                    &NewCard {
                        project: None,
                        column: Column::Backlog,
                        title: "Export",
                        description: "",
                        priority: Priority::Normal,
                        labels: &[],
                        assignee: None,
                        due: None,
                        blocked_by: &[],
                    },
                    &Who::You,
                )?;
                let n = card.number;
                insert(tx, post("a", "all", &format!("see #{n} and #99")))?;
                let said = format!("#{n} is done");
                insert(
                    tx,
                    NewMessage {
                        author: "developer",
                        author_kind: "bot",
                        trust: "bot",
                        ..post("b", "all", &said)
                    },
                )?;
                for (id, kind, visibility) in [
                    ("c", "forge", Visibility::All),
                    ("d", "shell", Visibility::Humans),
                    ("e", "you", Visibility::Humans),
                ] {
                    insert(
                        tx,
                        NewMessage {
                            author_kind: kind,
                            visibility,
                            ..post(id, "all", &said)
                        },
                    )?;
                }
                crate::events::about(tx.conn(), &cards::subject(n), 50)
            })
            .await
            .unwrap()
            .0;
        let mentions: Vec<serde_json::Value> = mentions
            .into_iter()
            .filter(|e| e.kind == "card.mentioned")
            .map(|e| e.data)
            .collect();
        let said: Vec<(&str, &str)> = mentions
            .iter()
            .map(|d| (d["message"].as_str().unwrap(), d["by"].as_str().unwrap()))
            .collect();
        assert_eq!(
            said,
            [("a", "you"), ("b", "bot:developer")],
            "not forge's notice, not what bots can't read"
        );
        assert_eq!(mentions[0]["channel"], "all");
        assert!(mentions[0].get("text").is_none(), "ids, never the text");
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
                        visibility: Visibility::Humans,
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
        assert_eq!(shared.visibility, Visibility::All);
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
    async fn a_notice_keeps_the_approval_it_is_about_in_history_and_its_event() {
        let (_dir, store) = store().await;
        let asks = Notice::Asks {
            id: 7,
            what: "developer asks to run `ls`".into(),
        };
        let (posted, events) = store
            .write(1, move |tx| {
                insert(tx, post("plain", "all", "hi"))?;
                insert(
                    tx,
                    NewMessage {
                        author: "forge",
                        author_kind: "forge",
                        approval: Some(&asks),
                        ..post("asked", "all", "developer asks to run `ls`. It waits …")
                    },
                )
            })
            .await
            .unwrap();
        let expected = Notice::Asks {
            id: 7,
            what: "developer asks to run `ls`".into(),
        };
        assert_eq!(posted.approval.as_ref(), Some(&expected));
        let event = events.last().unwrap();
        assert_eq!(
            event.data["approval"],
            serde_json::json!({ "asks": { "id": 7, "what": "developer asks to run `ls`" } })
        );
        let history = store.read(|c| history(c, "all", None, 10)).await.unwrap();
        let about: Vec<_> = history.iter().map(|m| m.approval.clone()).collect();
        assert_eq!(about, [None, Some(expected)]);

        store
            .write(2, |tx| {
                tx.conn()
                    .execute("UPDATE messages SET approval = '{\"closes\":7}'", [])?;
                Ok(())
            })
            .await
            .unwrap();
        store
            .read(|c| get(c, "asked"))
            .await
            .expect_err("an approval that doesn't read is refused");
    }

    #[tokio::test]
    async fn a_reply_keeps_its_number_in_history_and_its_event() {
        let (_dir, store) = store().await;
        let reply = |id, reply| NewMessage {
            author: "developer",
            author_kind: "bot",
            trust: "bot",
            run_id: Some("r1"),
            reply,
            ..post(id, "all", "Done.")
        };
        let (posted, events) = store
            .write(1, move |tx| {
                insert(tx, reply("a", Some(0)))?;
                insert(tx, reply("b", Some(1)))
            })
            .await
            .unwrap();
        assert_eq!(posted.reply, Some(1));
        assert_eq!(
            events.last().unwrap().data["reply"],
            serde_json::json!(1),
            "clients read it from the event"
        );
        let history = store.read(|c| history(c, "all", None, 10)).await.unwrap();
        let numbers: Vec<_> = history.iter().map(|m| m.reply).collect();
        assert_eq!(numbers, [Some(0), Some(1)]);
        let last = |run: &'static str| {
            let store = store.clone();
            async move { store.read(move |c| last_reply(c, run)).await.unwrap() }
        };
        assert_eq!(last("r1").await, Some(1));
        assert_eq!(last("r2").await, None, "a run that stored no reply");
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

    #[tokio::test]
    async fn a_message_whose_visibility_doesnt_read_is_corrupt_not_shown() {
        let (_dir, store) = store().await;
        store
            .write(1, |tx| {
                insert(tx, post("m1", "all", "hi"))?;
                tx.conn()
                    .execute("UPDATE messages SET visibility = 'bots'", [])?;
                Ok(())
            })
            .await
            .unwrap();
        store
            .read(|c| get(c, "m1"))
            .await
            .expect_err("an unknown visibility is refused");
    }
}
