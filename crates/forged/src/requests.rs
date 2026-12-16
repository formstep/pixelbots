//! Requests for work from one bot to another (spec §5.5, §6.2): an `@bot`
//! a bot writes starts nothing by itself. It waits for you as a run-start
//! approval, once per run and bot however often the run mentions it, with a
//! notice in the channel where it was written. Approving it starts the bot
//! with your approval (spec §7.5, `rpc/approvals/request.rs`).
//!
//! A bot's comment on a card asks the same way: what it says goes to each
//! bot's chat it mentions, as its message naming the card, and is asked
//! from there.

use crate::host::post_approval_notice;
use forge_core::approval::{Ask, MentionAsk, Notice, RunStartAsk};
use forge_core::chat::{Visibility, bot_chat};
use forge_store::approvals::{self, NewApproval};
use forge_store::messages::{self, NewMessage};
use forge_store::runs::Run;
use forge_store::{StoreError, Tx, runs};

/// Who a bot's comment asks, worked out before it's written (spec §6.2):
/// each bot of the factory it mentions but its own, and you if it mentions
/// you, with the ids what's written for them gets.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CommentAsks {
    pub bots: Vec<Asked>,
    /// The id of the notice that you're mentioned, if you are.
    pub you: Option<String>,
}

/// A bot a comment asks, and the ids of the message it's asked by and of
/// the notice that says so.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    pub bot: String,
    pub message: String,
    pub notice: String,
}

/// What a comment on card `number` says where it's passed on, in a bot's
/// chat: it names the card, by number only. The card's title may be a
/// bot's words, so it reaches the run with the card, fenced, not as part of
/// your message.
pub fn on_card(number: i64, text: &str) -> String {
    format!("On card #{number}: {text}")
}

/// The approval key of `run_id`'s request for `bot`: once per run and bot.
fn key(run_id: &str, bot: &str) -> String {
    format!("start:{run_id}:{bot}")
}

/// A bot's comment `text` on `card`, written by `run` in the caller's
/// transaction, asks as its message would (spec §5.5, §6.2): for each bot
/// the run hasn't asked yet, the comment goes to that bot's chat as the
/// run's message naming the card, and waits in Waiting as a request from
/// there; a mention of you waits as one.
pub fn from_comment(
    tx: &mut Tx<'_>,
    run: &Run,
    asks: &CommentAsks,
    card: i64,
    text: &str,
) -> Result<(), StoreError> {
    let said = on_card(card, text);
    for a in &asks.bots {
        if approvals::by_call(tx.conn(), &key(&run.id, &a.bot))?.is_some() {
            continue;
        }
        let channel = bot_chat(&a.bot);
        messages::insert(
            tx,
            NewMessage {
                id: &a.message,
                channel: &channel,
                author: &run.bot,
                author_kind: "bot",
                trust: "bot",
                text: &said,
                run_id: Some(&run.id),
                reply: None,
                visibility: Visibility::All,
                approval: None,
            },
        )?;
        let ask = RunStartAsk::new(&a.bot, &run.bot, &channel, run.number, &a.message, &said);
        requested(tx, ask, &run.id, &a.notice)?;
    }
    if let Some(notice) = &asks.you {
        let ask = MentionAsk::new(&run.bot, &run.channel, run.number, &said);
        crate::me::mentioned(tx, ask, &run.id, notice)?;
    }
    Ok(())
}

/// Put a bot's request for work in Waiting: `ask.by`'s run `run_id`
/// mentioned `ask.bot`. Neither the ask nor its notice is about the run, so
/// the run goes on and ends as it would, and the ask outlives it.
pub fn requested(
    tx: &mut Tx<'_>,
    mut ask: RunStartAsk,
    run_id: &str,
    notice_id: &str,
) -> Result<(), StoreError> {
    let key = key(run_id, &ask.bot);
    if approvals::by_call(tx.conn(), &key)?.is_some() {
        return Ok(());
    }
    // Read with the ask, so a taint that lands first is shown.
    ask.tainted = runs::get(tx.conn(), run_id)?.is_none_or(|r| r.tainted);
    let (by, bot, channel) = (ask.by.clone(), ask.bot.clone(), ask.channel.clone());
    let approval = approvals::ask(
        tx,
        NewApproval {
            ask: &Ask::RunStart(ask),
            run_id: None,
            call_key: Some(&key),
            requested_by: &by,
            channel: Some(&channel),
        },
    )?;
    let id = approval.id;
    let what = format!("{by} asks {bot} for work");
    let text = format!(
        "{what}; it's in Waiting (approval {id}). A bot can't start another bot: approve it \
         to start {bot} here."
    );
    let about = Notice::Asks { id, what };
    post_approval_notice(tx, notice_id, &channel, &text, None, "factory", &about)
}
