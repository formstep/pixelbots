//! What was said on a card: all of it, for a search; what the next run that
//! works on it is told; and what you wrote since one began.

use super::{COLUMNS, Message, from_row};
use crate::Result;
use forge_core::chat::{Place, Visibility};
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
    let mut st = conn.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM messages AS m
         WHERE visibility = ?2 AND author_kind IN ('you', 'bot')
             AND (channel = ?1
                 OR run_id IN (SELECT id FROM runs WHERE card = ?3) AND reply IS NOT NULL)
             AND (reply IS NULL
                 OR reply = (SELECT MAX(reply) FROM messages WHERE run_id = m.run_id))
         ORDER BY seq"
    ))?;
    let place = Place::Card(number).to_string();
    let rows = st.query_map(params![place, Visibility::All.as_str(), number], from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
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
                told_of_card(tx.conn(), n)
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
                Ok(since)
            })
            .await
            .unwrap();
        let since: Vec<_> = since.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(since, ["new", "newer"]);
    }
}
