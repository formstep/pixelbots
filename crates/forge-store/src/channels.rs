//! The places that have a history in this database (ADR 46): the lead's
//! chat, projects and cards, each by the name that messages and runs keep in
//! their `channel`.
//!
//! A row says that something may be stored under the name, and no more: a
//! channel of before keeps its row and its messages, and nobody writes
//! there until a project is made under its name; nor ever in the chat a bot
//! had of its own (ADR 51), kept as `@qa`. Whether there is such a chat is
//! [`crate::projects::Projects::chat`]'s.

use crate::{Result, Tx};
use forge_core::chat::{LEAD_CHAT, Place};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::json;

/// The lead's chat is a place to write in, from a factory's first load.
///
/// `loaded` is the snapshot of a load that's new: the event names it,
/// so a client knows the `factory.loaded` of the same write announces the
/// chat too. Whether it was made now.
pub fn of_lead(tx: &mut Tx<'_>, loaded: Option<&str>) -> Result<bool> {
    made(tx, LEAD_CHAT, "factory", loaded)
}

/// A channel of any name, for tests: Forge itself makes only the lead's
/// chat, projects' and cards'. `source` is `factory`, or `bot` for a bot's
/// chat of before.
pub fn ensure(tx: &mut Tx<'_>, name: &str, source: &str) -> Result<bool> {
    made(tx, name, source, None)
}

fn made(tx: &mut Tx<'_>, name: &str, source: &str, loaded: Option<&str>) -> Result<bool> {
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

/// Move what stands in the own chat of `lead`, the factory's lead, to the
/// lead's chat (ADR 50).
///
/// Its messages stand there in the order they were written; its runs,
/// workflow runs and asks go with them, since each answers where it's asked.
/// Which bot leads is the factory's files' to say, so it's no migration of
/// the store's: forged does it with each load, and does nothing where
/// there's nothing left to move.
pub fn join_leads(tx: &Tx<'_>, lead: &str) -> Result<()> {
    let own = Place::Bot(lead).to_string();
    if !exists(tx.conn(), &own)? {
        return Ok(());
    }
    let joined = Place::Lead.to_string();
    for table in ["messages", "runs", "workflow_runs", "approvals"] {
        let sql = format!("UPDATE {table} SET channel = ?2 WHERE channel = ?1");
        tx.conn().execute(&sql, [&own, &joined])?;
    }
    // These say in themselves too where their message is.
    tx.conn().execute(
        "UPDATE approvals SET payload = json_set(payload, '$.channel', ?2)
         WHERE kind IN ('mention', 'run_start') AND json_extract(payload, '$.channel') = ?1",
        [&own, &joined],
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
    use crate::messages::{self, NewMessage};
    use crate::testing::{insert_run, store};
    use crate::{Store, approvals, runs};
    use forge_core::approval::{ApprovalStatus, Ask, MentionAsk, RunStartAsk};
    use forge_core::chat::Visibility;

    /// Your messages, each in its place, in the order they're written.
    async fn say(store: &Store, said: &'static [(&'static str, &'static str)]) {
        let write = move |tx: &mut Tx<'_>| {
            for (id, channel) in said {
                let message = NewMessage {
                    id,
                    channel,
                    author: "you",
                    author_kind: "you",
                    trust: "you",
                    text: id,
                    run_id: None,
                    reply: None,
                    visibility: Visibility::All,
                    approval: None,
                };
                messages::insert(tx, message)?;
            }
            Ok(())
        };
        store.write(2, write).await.expect("written");
    }

    /// The messages of `channel`, by id.
    async fn read(store: &Store, channel: &'static str) -> Vec<String> {
        let page = move |c: &Connection| messages::for_bots(c, channel, 10);
        let page = store.read(page).await.expect("read");
        page.into_iter().map(|m| m.id).collect()
    }

    async fn join(store: &Store, lead: &'static str) {
        let joined = store.write(3, move |tx| join_leads(tx, lead)).await;
        joined.expect("joined");
    }

    /// What was said in the lead's own chat and in `all` is one
    /// conversation, in the order it was said; another bot's is its own.
    #[tokio::test]
    async fn the_leads_own_messages_stand_among_the_others_in_time_order() {
        let (_dir, store) = store().await;
        let chats = |tx: &mut Tx<'_>| {
            ensure(tx, "@lead", "bot")?;
            ensure(tx, "@qa", "bot")
        };
        store.write(1, chats).await.expect("made");
        let before = &[("1", "all"), ("2", "@lead"), ("3", "@qa"), ("4", "all")];
        say(&store, before).await;
        say(&store, &[("5", "@lead")]).await;
        join(&store, "lead").await;
        assert_eq!(read(&store, "all").await, ["1", "2", "4", "5"]);
        assert_eq!(read(&store, "@lead").await, [""; 0]);
        assert_eq!(read(&store, "@qa").await, ["3"]);
        // A run of its that was going on wrote there since.
        say(&store, &[("6", "all"), ("7", "@lead"), ("8", "all")]).await;
        join(&store, "lead").await;
        let all = ["1", "2", "4", "5", "6", "7", "8"];
        assert_eq!(read(&store, "all").await, all);
    }

    /// With no message in either, and in a factory that never had a chat of
    /// the lead's own, there's nothing to do.
    #[tokio::test]
    async fn a_lead_without_messages_of_its_own_changes_nothing() {
        let (_dir, store) = store().await;
        join(&store, "lead").await;
        assert_eq!(read(&store, "all").await, [""; 0]);
        store
            .write(1, |tx| ensure(tx, "@lead", "bot"))
            .await
            .expect("made");
        join(&store, "lead").await;
        assert_eq!(read(&store, "all").await, [""; 0]);
        say(&store, &[("1", "all")]).await;
        join(&store, "lead").await;
        assert_eq!(read(&store, "all").await, ["1"]);
    }

    /// A run answers, and an ask is shown, where they were asked for.
    #[tokio::test]
    async fn the_runs_and_asks_of_the_leads_chat_go_with_it() {
        let (_dir, store) = store().await;
        let mention = |bot: &str| {
            Ask::Mention(MentionAsk {
                bot: bot.into(),
                channel: format!("@{bot}"),
                run: 1,
                text: "@you, look".into(),
                message: None,
                tainted: false,
            })
        };
        let wanted = RunStartAsk::new("qa", "lead", "@lead", 1, "m", "@qa test it");
        let asks = [mention("lead"), Ask::RunStart(wanted), mention("qa")];
        let write = move |tx: &mut Tx<'_>| {
            ensure(tx, "@lead", "bot")?;
            insert_run(tx, "r")?;
            tx.conn().execute("UPDATE runs SET channel = '@lead'", [])?;
            for (ask, channel) in asks.iter().zip(["@lead", "@lead", "@qa"]) {
                let new = approvals::NewApproval {
                    ask,
                    run_id: Some("r"),
                    call_key: None,
                    requested_by: "lead",
                    channel: Some(channel),
                };
                approvals::ask(tx, new)?;
            }
            join_leads(tx, "lead")?;
            let run = runs::get(tx.conn(), "r")?.expect("the run");
            let mut places = vec![run.channel];
            for ask in approvals::with_status(tx.conn(), ApprovalStatus::Pending, 10)? {
                places.extend(ask.channel.clone());
                places.push(match ask.ask {
                    Ask::Mention(m) => m.channel,
                    Ask::RunStart(r) => r.channel,
                    other => panic!("{other:?}"),
                });
            }
            Ok(places)
        };
        let (places, _) = store.write(2, write).await.expect("written");
        assert_eq!(places, ["all", "all", "all", "all", "all", "@qa", "@qa"]);
    }

    #[tokio::test]
    async fn a_chat_names_the_load_that_made_it_and_only_once() {
        let (_dir, store) = store().await;
        let (made, told) = store
            .write(1, |tx| {
                // The fixture made it already.
                tx.conn().execute("DELETE FROM channels", [])?;
                Ok([
                    of_lead(tx, Some("ab12"))?,
                    of_lead(tx, Some("cd34"))?,
                    ensure(tx, "retro", "factory")?,
                ])
            })
            .await
            .unwrap();
        assert_eq!(made, [true, false, true]);
        let told: Vec<_> = told.into_iter().map(|e| (e.subject, e.data)).collect();
        assert_eq!(
            told,
            [
                (
                    "channel:all".to_string(),
                    json!({ "name": "all", "source": "factory", "snapshot": "ab12" })
                ),
                (
                    "channel:retro".to_string(),
                    json!({ "name": "retro", "source": "factory" })
                ),
            ]
        );
    }
}
