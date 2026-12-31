//! Chat messages, in each place's order. Posting one appends `message.posted`.

mod on_card;

pub use on_card::{
    CardReply, said_on_card, told_of_card, visit_card, visit_card_since, yours_since,
};

use crate::{Result, StoreError, Tx, channels, named, unknown};
use forge_core::approval::Notice;
use forge_core::arrival::News;
use forge_core::caller::Caller;
use forge_core::chat::{Place, Visibility, card_refs};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::Serialize;
use std::collections::HashMap;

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
    /// For a notice from Forge about a card's work coming in: what came of
    /// it.
    pub news: Option<News>,
    /// For a notice from Forge that your Claude limit is reached: when it
    /// resets.
    pub limit_resets_at_ms: Option<i64>,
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
     visibility, approval, reply, tainted, news, limit_resets_at";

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
        visibility: named(r, 9, "visibility", Visibility::parse)?,
        approval: r
            .get::<_, Option<String>>(10)?
            .map(|json| serde_json::from_str(&json).map_err(|_bad| unknown("approval", &json)))
            .transpose()?,
        reply: r.get(11)?,
        tainted: r.get(12)?,
        news: crate::json_if_any(r, 13)?,
        limit_resets_at_ms: r.get(14)?,
    })
}

/// What a notice from Forge says beside its words, for a client to draw.
#[derive(Debug, Default)]
struct Beside {
    news: Option<News>,
    limit_resets_at_ms: Option<i64>,
    limit_reset_said: Option<bool>,
    /// The paired phone you wrote it on: its event says so, the message
    /// doesn't.
    phone: Option<u32>,
}

/// Claude Code's reset time, or Forge's retry time when none was said.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LimitReset {
    Said(i64),
    RetryAt(i64),
    /// An older notice kept the time, but not who chose it.
    Unrecorded(i64),
}

impl LimitReset {
    pub fn at_ms(self) -> i64 {
        match self {
            Self::Said(at) | Self::RetryAt(at) | Self::Unrecorded(at) => at,
        }
    }
}

pub fn insert(tx: &mut Tx<'_>, m: NewMessage<'_>) -> Result<Message> {
    write(tx, m, Beside::default())
}

/// Insert `m`, which you wrote where `by` says.
pub fn insert_from(tx: &mut Tx<'_>, m: NewMessage<'_>, by: Caller) -> Result<Message> {
    let beside = Beside {
        phone: by.phone(),
        ..Beside::default()
    };
    write(tx, m, beside)
}

/// Insert Forge's notice `m` that says `news` of a card's work.
pub fn insert_news(tx: &mut Tx<'_>, m: NewMessage<'_>, news: News) -> Result<Message> {
    let beside = Beside {
        news: Some(news),
        ..Beside::default()
    };
    write(tx, m, beside)
}

/// Insert Forge's notice `m` that your Claude limit is reached, keeping
/// whether its time is Claude Code's reset or Forge's retry.
pub fn insert_limit(tx: &mut Tx<'_>, m: NewMessage<'_>, reset: LimitReset) -> Result<Message> {
    let beside = Beside {
        limit_resets_at_ms: Some(reset.at_ms()),
        limit_reset_said: match reset {
            LimitReset::Said(_) => Some(true),
            LimitReset::RetryAt(_) => Some(false),
            LimitReset::Unrecorded(_) => None,
        },
        ..Beside::default()
    };
    write(tx, m, beside)
}

/// Forge's notice that a run reached your Claude limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LimitTold {
    pub at_ms: i64,
    pub reset: LimitReset,
}

/// Forge's newest notice that `run` reached the limit.
pub fn limit_told(conn: &Connection, run: &str) -> Result<Option<LimitTold>> {
    let told = |r: &Row<'_>| {
        let at = r.get(1)?;
        let reset = match r.get::<_, Option<bool>>(2)? {
            Some(false) => LimitReset::RetryAt(at),
            Some(true) => LimitReset::Said(at),
            None => LimitReset::Unrecorded(at),
        };
        Ok(LimitTold {
            at_ms: r.get(0)?,
            reset,
        })
    };
    Ok(conn
        .prepare_cached(
            "SELECT created_at, limit_resets_at, limit_reset_said FROM messages
             WHERE run_id = ?1 AND limit_resets_at IS NOT NULL
             ORDER BY seq DESC LIMIT 1",
        )?
        .query_row([run], told)
        .optional()?)
}

fn write(tx: &mut Tx<'_>, m: NewMessage<'_>, beside: Beside) -> Result<Message> {
    if !channels::exists(tx.conn(), m.channel)? {
        return Err(StoreError::NotFound(match Place::read(m.channel) {
            Some(Place::Card(number)) => format!("no card #{number}"),
            _ => format!("there's no `{}` to write in", m.channel),
        }));
    }
    let approval = m
        .approval
        .map(serde_json::to_string)
        .transpose()
        .map_err(|e| StoreError::Corrupt(format!("a notice's approval: {e}")))?;
    let Beside {
        news,
        limit_resets_at_ms,
        limit_reset_said,
        phone,
    } = beside;
    let said = news.as_ref().map(serde_json::to_string).transpose();
    let said = said.map_err(|e| StoreError::Corrupt(format!("a notice's news: {e}")))?;
    // Whether its run is tainted is read here, in the transaction that
    // writes it: what the run had read by then.
    let tainted = match m.run_id {
        Some(run) => crate::runs::tainted(tx.conn(), run)?,
        None => false,
    };
    tx.conn().execute(
        "INSERT INTO messages
             (id, channel, author, author_kind, trust, text, run_id, created_at, visibility,
              approval, reply, tainted, news, limit_resets_at, limit_reset_said)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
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
            tainted,
            said,
            limit_resets_at_ms,
            limit_reset_said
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
        news,
        limit_resets_at_ms,
    };
    let mut data = serde_json::to_value(&message).unwrap_or_default();
    crate::events::say_via(&mut data, phone);
    tx.event("message.posted", &format!("channel:{}", m.channel), data)?;
    mentioned_cards(tx, &message)?;
    Ok(message)
}

/// The cards a message refers to as `#62` (spec §6.2) are told of it: an
/// event on each that names the message, so a card lists where it was
/// talked about, but not what's written on it, which stands there already.
/// Only what you or a bot wrote for bots to read counts:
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
    let on = Place::read(&message.channel);
    for number in card_refs(&message.text) {
        if on == Some(Place::Card(number)) || crate::cards::get(tx.conn(), number)?.is_none() {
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

/// The `limit` newest messages in a place before `before`, oldest first.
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

/// What a bot may see of a chat: the `limit` newest of what was said there,
/// oldest first. Neither what's hidden from bots nor Forge's notices, which
/// no bot is given, are among them.
pub fn for_bots(conn: &Connection, channel: &str, limit: u32) -> Result<Vec<Message>> {
    for_bots_up_to(conn, channel, i64::MAX, limit)
}

/// What a bot could see of a chat when its message `seq` was the newest.
pub fn for_bots_up_to(
    conn: &Connection,
    channel: &str,
    seq: i64,
    limit: u32,
) -> Result<Vec<Message>> {
    let mut st = conn.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM messages WHERE channel = ?1 AND visibility = ?3 AND seq <= ?4
             AND author_kind <> 'forge'
         ORDER BY seq DESC LIMIT ?2"
    ))?;
    let all = Visibility::All.as_str();
    let rows = st.query_map(params![channel, limit, all, seq], from_row)?;
    let mut out: Vec<Message> = rows.collect::<rusqlite::Result<_>>()?;
    out.reverse();
    Ok(out)
}

/// Share a message that was hidden from bots with the chat's bots.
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

/// What `run` wrote last in its chat, whole, as [`last_of`] finds it.
pub fn last_said(conn: &Connection, run: &str) -> Result<Option<String>> {
    Ok(last_of(conn, run)?.map(|message| message.text))
}

/// The last message `run` wrote in its chat. Nothing for one that hasn't
/// written there: what Forge says of a run isn't the run's.
pub fn last_of(conn: &Connection, run: &str) -> Result<Option<Message>> {
    Ok(conn
        .prepare_cached(&format!(
            "SELECT {COLUMNS} FROM messages
             WHERE run_id = ?1 AND author_kind = 'bot' AND reply IS NOT NULL
             ORDER BY reply DESC LIMIT 1"
        ))?
        .query_row([run], from_row)
        .optional()?)
}

/// The newest message that any of `runs` wrote in its chat.
pub fn newest_of(conn: &Connection, runs: &[&str]) -> Result<Option<Message>> {
    let runs = serde_json::to_string(runs).unwrap_or_default();
    Ok(conn
        .prepare_cached(&format!(
            "SELECT {COLUMNS} FROM messages
             WHERE run_id IN (SELECT value FROM json_each(?1))
                 AND author_kind = 'bot' AND reply IS NOT NULL
             ORDER BY seq DESC LIMIT 1"
        ))?
        .query_row([runs], from_row)
        .optional()?)
}

/// How [`last_said`] begins for each of `runs` that wrote anything, by run:
/// its first `most` characters.
pub fn last_said_by(
    conn: &Connection,
    runs: &[&str],
    most: u32,
) -> Result<HashMap<String, String>> {
    // SQLite takes the bare `text` from the row that has the maximum.
    beginnings(
        conn,
        "SELECT run_id, substr(text, 1, ?2), MAX(reply) FROM messages
         WHERE run_id IN (SELECT value FROM json_each(?1))
             AND author_kind = 'bot' AND reply IS NOT NULL
         GROUP BY run_id",
        runs,
        most,
    )
}

/// How each of the messages `ids` that you or a bot wrote begins, by its id:
/// its first `most` characters.
pub fn beginnings_of(
    conn: &Connection,
    ids: &[&str],
    most: u32,
) -> Result<HashMap<String, String>> {
    beginnings(
        conn,
        "SELECT id, substr(text, 1, ?2) FROM messages
         WHERE id IN (SELECT value FROM json_each(?1)) AND author_kind IN ('you', 'bot')",
        ids,
        most,
    )
}

fn beginnings(
    conn: &Connection,
    sql: &str,
    of: &[&str],
    most: u32,
) -> Result<HashMap<String, String>> {
    let of = serde_json::to_string(of).unwrap_or_default();
    let mut st = conn.prepare_cached(sql)?;
    let rows = st.query_map(params![of, most], |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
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
                        project: "shop",
                        column: Column::Backlog,
                        column_id: None,
                        title: "Export",
                        description: "",
                        priority: Priority::Normal,
                        labels: &[],
                        assignee: None,
                        due: None,
                        blocked_by: &[],
                        run: None,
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
                insert(tx, post("f", &format!("#{n}"), &said))?;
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
            "not forge's notice, not what bots can't read, not what's on the card itself"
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

    /// Only the event of what you wrote on a phone says so.
    #[tokio::test]
    async fn what_you_wrote_on_a_phone_says_which_in_its_event() {
        let (_dir, store) = store().await;
        let (_, events) = store
            .write(1, |tx| {
                insert_from(tx, post("a", "all", "on the Mac"), Caller::Mac)?;
                insert_from(tx, post("b", "all", "on the way"), Caller::Phone(3))
            })
            .await
            .unwrap();
        let via: Vec<_> = events.iter().map(|e| e.data.get("via").cloned()).collect();
        assert_eq!(via, [None, Some(serde_json::json!({ "phone": 3 }))]);
    }

    /// What came after a message isn't in what a bot could see of the
    /// chat then, and what was hidden from bots still isn't.
    #[tokio::test]
    async fn a_channel_up_to_a_message_ends_with_it() {
        let (_dir, store) = store().await;
        let (seen, _) = store
            .write(1, |tx| {
                insert(tx, post("a", "all", "hello"))?;
                let hidden = NewMessage {
                    visibility: Visibility::Humans,
                    ..post("b", "all", "$ ls")
                };
                insert(tx, hidden)?;
                crate::channels::ensure(tx, "incidents", "test")?;
                insert(tx, post("elsewhere", "incidents", "hello"))?;
                let asked = insert(tx, post("c", "all", "@all how is it going?"))?;
                insert(tx, post("d", "all", "Fine."))?;
                let ids = |limit| -> Result<Vec<String>> {
                    let seen = for_bots_up_to(tx.conn(), "all", asked.seq, limit)?;
                    Ok(seen.into_iter().map(|m| m.id).collect())
                };
                Ok([ids(10)?, ids(1)?])
            })
            .await
            .unwrap();
        assert_eq!(seen, [vec!["a", "c"], vec!["c"]]);
    }

    /// However many notices Forge writes, they take no message's place.
    #[tokio::test]
    async fn forges_notices_arent_counted_in_what_a_bot_sees() {
        let (_dir, store) = store().await;
        let (seen, _) = store
            .write(1, |tx| {
                for id in ["a", "b", "c"] {
                    insert(tx, post(id, "all", "hello"))?;
                    let notice = format!("after {id}");
                    let notice = NewMessage {
                        author: "forge",
                        author_kind: "forge",
                        ..post(&notice, "all", "a run was interrupted")
                    };
                    insert(tx, notice)?;
                }
                for_bots(tx.conn(), "all", 2)
            })
            .await
            .unwrap();
        let seen: Vec<_> = seen.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(seen, ["b", "c"]);
    }

    /// What came of a run is the last thing its bot wrote: not what it wrote
    /// on the way, nor what Forge says of the run after it.
    #[tokio::test]
    async fn a_run_last_said_its_newest_reply_and_nothing_forge_says_of_it() {
        let (_dir, store) = store().await;
        let from = |run, author_kind, reply, message| NewMessage {
            author_kind,
            run_id: Some(run),
            reply,
            ..message
        };
        store
            .write(1, move |tx| {
                insert(tx, post("asked", "all", "@qa check the export, please"))?;
                insert(tx, from("r1", "bot", Some(0), post("a", "all", "On it.")))?;
                insert(
                    tx,
                    from("r1", "bot", Some(1), post("b", "all", "Größe stimmt.")),
                )?;
                insert(
                    tx,
                    from("r1", "forge", None, post("c", "all", "qa asks to run `ls`")),
                )?;
                insert(tx, from("r2", "bot", Some(0), post("d", "all", "Two.")))?;
                insert(tx, from("r3", "shell", None, post("e", "all", "$ ls")))
            })
            .await
            .unwrap();
        let (whole, silent, by_run, asked) = store
            .read(|c| {
                Ok((
                    last_said(c, "r1")?,
                    last_said(c, "r3")?,
                    last_said_by(c, &["r1", "r2", "r3", "gone"], 5)?,
                    beginnings_of(c, &["asked", "c", "e", "gone"], 9)?,
                ))
            })
            .await
            .unwrap();
        assert_eq!(whole.as_deref(), Some("Größe stimmt."));
        assert_eq!(silent, None);
        let of = |pairs: &[(&str, &str)]| -> HashMap<String, String> {
            let owned = pairs
                .iter()
                .map(|(id, text)| ((*id).into(), (*text).into()));
            owned.collect()
        };
        assert_eq!(by_run, of(&[("r1", "Größe"), ("r2", "Two.")]));
        assert_eq!(asked, of(&[("asked", "@qa check")]), "yours, not Forge's");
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
        for not_a_card in ["#0", "#1", "#1x", "#01"] {
            let sent = store.write(1, |tx| insert(tx, post("x", not_a_card, "hi")));
            assert!(matches!(sent.await, Err(StoreError::NotFound(_))));
        }
    }

    /// Whether a message is a bot's word or a run's that read untrusted
    /// content is kept with it on a card as in a project, and making the
    /// card tells nobody of a new chat.
    #[tokio::test]
    async fn a_card_is_written_on_from_when_it_is_made() {
        use crate::cards::testing::make;
        use forge_core::board::Column;
        let (_dir, store) = store().await;
        let (said, events) = store
            .write(1, |tx| {
                let n = make(tx, "Export CSV", Column::Backlog)?;
                let on = format!("#{n}");
                crate::testing::insert_run(tx, "r")?;
                crate::runs::taint(tx, "r", "a web page")?;
                insert(tx, post("a", &on, "Test it."))?;
                let by_run = NewMessage {
                    author: "qa",
                    author_kind: "bot",
                    trust: "bot",
                    run_id: Some("r"),
                    ..post("b", &on, "Read it.")
                };
                insert(tx, by_run)?;
                let forges = NewMessage {
                    author_kind: "forge",
                    ..post("c", &on, "Its run failed.")
                };
                insert(tx, forges)?;
                let yours = NewMessage {
                    visibility: Visibility::Humans,
                    ..post("d", &on, "$ ls")
                };
                insert(tx, yours)?;
                said_on_card(tx.conn(), n)
            })
            .await
            .unwrap();
        let said: Vec<_> = said.iter().map(|m| (m.id.as_str(), m.tainted)).collect();
        assert_eq!(said, [("a", false), ("b", true)]);
        assert!(events.iter().all(|e| e.kind != "channel.created"));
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
