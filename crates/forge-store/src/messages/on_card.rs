//! What was said on a card: all of it, for a search; what the next run that
//! works on it is told; and what you wrote since one began.

use super::{COLUMNS, Message, from_row};
use crate::Result;
use forge_core::chat::{Place, Visibility};
use forge_core::run::RunStatus;

/// Only the run metadata needed beside a card's last reply, not its full
/// config, budget or workspace. Selected with the message in one query.
#[derive(Debug)]
pub struct CardReply {
    pub number: i64,
    pub bot: String,
    pub status: RunStatus,
}

/// Visit the opening and reader's identical visible, last-reply selection.
/// This workflow's replies are excluded in SQL, before counts or taint.
/// No transcript or per-message run query is retained by this selector.
pub fn visit_card(
    conn: &Connection,
    number: i64,
    within: Option<&str>,
    visit: impl FnMut(Message, Option<CardReply>) -> Result<()>,
) -> Result<()> {
    selected(conn, number, within, None, visit)
}

/// The same last replies and visible bot comments, but only on this card
/// since the run's creation event (the queued copy's catch-up).
pub fn visit_card_since(
    conn: &Connection,
    number: i64,
    subject: &str,
    visit: impl FnMut(Message, Option<CardReply>) -> Result<()>,
) -> Result<()> {
    selected(conn, number, None, Some(subject), visit)
}

fn selected(
    conn: &Connection,
    number: i64,
    within: Option<&str>,
    since: Option<&str>,
    mut visit: impl FnMut(Message, Option<CardReply>) -> Result<()>,
) -> Result<()> {
    let columns = COLUMNS.split(',').map(|c| format!("m.{}", c.trim())).collect::<Vec<_>>().join(", ");
    let mut st = conn.prepare_cached(&format!(
        "SELECT {columns}, r.number, r.bot, r.status FROM messages AS m
         LEFT JOIN runs AS r ON r.id = m.run_id AND m.reply IS NOT NULL
         WHERE m.visibility = ?2 AND m.author_kind IN ('you', 'bot')
             AND (m.channel = ?1
                 OR m.run_id IN (SELECT id FROM runs WHERE card = ?3) AND m.reply IS NOT NULL)
             AND (m.reply IS NULL
                 OR m.reply = (SELECT MAX(reply) FROM messages WHERE run_id = m.run_id))
             AND (?4 IS NULL OR r.workflow_run IS NULL OR r.workflow_run != ?4)
             AND (?5 IS NULL OR m.author_kind = 'bot' AND m.channel = ?1 AND m.id IN
                 (SELECT json_extract(data, '$.id') FROM events
                  WHERE subject = ?6 AND +kind = 'message.posted'
                      AND seq > (SELECT MIN(seq) FROM events WHERE subject = ?5)))
         ORDER BY m.seq"
    ))?;
    let place = Place::Card(number).to_string();
    let posted = format!("channel:{place}");
    let mut rows = st.query(params![place, Visibility::All.as_str(), number, within, since, posted])?;
    while let Some(row) = rows.next()? {
        let reply = row.get::<_, Option<i64>>(15)?.map(|number| {
            Ok::<_, rusqlite::Error>(CardReply {
                number,
                bot: row.get(16)?,
                status: crate::named(row, 17, "status", RunStatus::parse)?,
            })
        }).transpose()?;
        visit(from_row(row)?, reply)?;
    }
    Ok(())
}
use rusqlite::{Connection, params};

/// What you and bots said on card `number`, oldest first: not Forge's lines
/// there, nor what's hidden from bots.
pub fn said_on_card(conn: &Connection, number: i64) -> Result<Vec<Message>> {
    let mut st = conn.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM messages
         WHERE channel = ?1 AND visibility = ?2 AND author_kind IN ('you', 'bot') ORDER BY seq"
    ))?;
    let place = Place::Card(number).to_string();
    let rows = st.query_map(params![place, Visibility::All.as_str()], from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// What of it a run is told, oldest first: all that you wrote, the comments
/// bots left, and of each run its last reply only.
///
/// The card's own runs from before they talked on it count too, wherever
/// they said it.
pub fn told_of_card(conn: &Connection, number: i64) -> Result<Vec<Message>> {
    let mut told = Vec::new();
    visit_card(conn, number, None, |message, _| {
        told.push(message);
        Ok(())
    })?;
    Ok(told)
}

/// What you wrote on card `number` since `subject` (`run:12`,
/// `workflow:3`) came to be, oldest first: what a run made then, whose
/// opening is made with it, can't have read.
///
/// The event log orders the two: each message and each run is in it, in the
/// transaction that made it.
pub fn yours_since(conn: &Connection, number: i64, subject: &str) -> Result<Vec<Message>> {
    since(conn, number, subject, "you")
}

/// What bots said on card `number` since `subject` came to be, as
/// [`yours_since`] has what you wrote, and as [`told_of_card`] has it: of
/// each run its last reply only.
pub fn bots_since(conn: &Connection, number: i64, subject: &str) -> Result<Vec<Message>> {
    let told = told_of_card(conn, number)?;
    let mut since = since(conn, number, subject, "bot")?;
    since.retain(|message| told.iter().any(|told| told.id == message.id));
    Ok(since)
}

fn since(conn: &Connection, number: i64, subject: &str, author_kind: &str) -> Result<Vec<Message>> {
    let mut st = conn.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM messages
         WHERE author_kind = ?5 AND visibility = ?2 AND id IN
             (SELECT json_extract(data, '$.id') FROM events
              WHERE subject = ?3 AND +kind = 'message.posted'
                  AND seq > (SELECT MIN(seq) FROM events WHERE subject = ?4))
             AND channel = ?1
         ORDER BY seq"
    ))?;
    let place = Place::Card(number).to_string();
    let posted = format!("channel:{place}");
    let all = Visibility::All.as_str();
    let rows = st.query_map(params![place, all, posted, subject, author_kind], from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cards::testing::make;
    use crate::messages::{NewMessage, insert};
    use crate::testing::{insert_run, store};
    use forge_core::board::Column;

    fn post<'a>(id: &'a str, channel: &'a str, by: (&'a str, &'a str)) -> NewMessage<'a> {
        NewMessage {
            id,
            channel,
            author: by.0,
            author_kind: by.1,
            trust: by.1,
            text: id,
            run_id: None,
            reply: None,
            visibility: Visibility::All,
            approval: None,
        }
    }

    const YOU: (&str, &str) = ("you", "you");
    const DEV: (&str, &str) = ("developer", "bot");

    #[tokio::test]
    async fn a_run_is_told_your_words_comments_and_each_runs_last_reply() {
        let (_dir, store) = store().await;
        let (told, _) = store
            .write(1, |tx| {
                let n = make(tx, "Export CSV", Column::Backlog)?;
                let on = format!("#{n}");
                for run in ["before", "asked", "other"] {
                    insert_run(tx, run)?;
                }
                let own = "UPDATE runs SET card = ?1 WHERE id = 'before'";
                tx.conn().execute(own, [n])?;
                let reply = |id, channel, run, reply| NewMessage {
                    run_id: Some(run),
                    reply: Some(reply),
                    ..post(id, channel, DEV)
                };
                // The card's own run, from when it talked in a chat.
                insert(tx, reply("step", "all", "before", 0))?;
                insert(tx, reply("last", "all", "before", 1))?;
                insert(tx, reply("elsewhere", "all", "other", 0))?;
                insert(tx, post("yours", &on, YOU))?;
                insert(tx, reply("looking", &on, "asked", 0))?;
                insert(tx, reply("found", &on, "asked", 3))?;
                let comment = NewMessage {
                    run_id: Some("asked"),
                    ..post("comment", &on, DEV)
                };
                insert(tx, comment)?;
                insert(tx, post("forge's", &on, ("forge", "forge")))?;
                let hidden = NewMessage {
                    visibility: Visibility::Humans,
                    ..post("hidden", &on, YOU)
                };
                insert(tx, hidden)?;
                let mut visits = Vec::new();
                visit_card(tx.conn(), n, None, |message, reply| {
                    if message.reply.is_some() {
                        let reply = reply.expect("reply metadata selected alongside the message");
                        assert!(reply.number > 0);
                        assert_eq!(reply.bot, "developer");
                    } else {
                        assert!(reply.is_none(), "comments do not gain reply metadata");
                    }
                    visits.push(message);
                    Ok(())
                })?;
                assert_eq!(visits, told_of_card(tx.conn(), n)?);
                Ok(visits)
            })
            .await
            .unwrap();
        let told: Vec<_> = told.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(told, ["last", "yours", "found", "comment"]);
    }

    /// All of it at one time by the clock: what was written first decides.
    /// A run that's queued again, as you resume it, had read no more.
    #[tokio::test]
    async fn what_you_wrote_since_a_run_was_made_is_told_by_the_log() {
        use forge_core::run::RunStatus::{Interrupted, Queued, Running};
        let (_dir, store) = store().await;
        let (since, _) = store
            .write(1, |tx| {
                let n = make(tx, "Export CSV", Column::Backlog)?;
                let on = format!("#{n}");
                insert(tx, post("read", &on, YOU))?;
                let run = insert_run(tx, "r")?;
                insert(tx, post("new", &on, YOU))?;
                insert(tx, post("a bot's", &on, DEV))?;
                insert(tx, post("elsewhere", "all", YOU))?;
                for to in [Running, Interrupted, Queued] {
                    crate::runs::set_status(tx, "r", to, None, None)?;
                }
                insert(tx, post("newer", &on, YOU))?;
                let since = yours_since(tx.conn(), n, &format!("run:{}", run.number))?;
                assert!(yours_since(tx.conn(), n, "run:99")?.is_empty(), "no run");
                let bots = bots_since(tx.conn(), n, &format!("run:{}", run.number))?;
                let bots: Vec<_> = bots.iter().map(|m| m.id.as_str()).collect();
                assert_eq!(bots, ["a bot's"]);
                let mut visited = Vec::new();
                visit_card_since(tx.conn(), n, &format!("run:{}", run.number), |message, _| {
                    visited.push(message.id);
                    Ok(())
                })?;
                assert_eq!(visited, bots, "queued selection matches the existing visibility and event cutoff");
                Ok(since)
            })
            .await
            .unwrap();
        let since: Vec<_> = since.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(since, ["new", "newer"]);
    }
}
