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
use forge_core::chat::{Visibility, bot_chat, mentions};
use forge_core::ids::IdGen;
use forge_store::approvals::{self, NewApproval};
use forge_store::messages::{self, NewMessage};
use forge_store::runs::Run;
use forge_store::{StoreError, Tx, runs};

/// Who a bot's words ask (spec §5.5, §6.2): each bot of the factory they
/// mention but the writer's own (`@all` is none: written by a bot, it asks
/// nobody), and whether they mention you.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Asks {
    pub bots: Vec<String>,
    pub you: bool,
}

impl Asks {
    /// What `text`, written by the bot `writer`, asks: `is_bot` says
    /// whether a name is a bot's of the factory, `is_you` whether it's you.
    pub fn of(
        text: &str,
        writer: &str,
        is_bot: impl Fn(&str) -> bool,
        is_you: impl Fn(&str) -> bool,
    ) -> Self {
        let mut asks = Self::default();
        for m in mentions(text) {
            if is_bot(&m) {
                if m != writer {
                    asks.bots.push(m);
                }
            } else if is_you(&m) {
                asks.you = true;
            }
        }
        asks
    }
}

/// Where a bot's words that ask were written.
#[derive(Debug, Clone, Copy)]
pub enum Said<'a> {
    /// As the message `message` in the run's channel.
    InChannel { message: &'a str },
    /// As a comment on card `card`: passed on to each bot it asks, in that
    /// bot's chat.
    OnCard(i64),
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

/// Put what `run`'s words `text` ask in Waiting, in the caller's
/// transaction, which writes them (spec §5.5, §6.2): a request for each bot
/// in `asks`, once per run and bot, and a mention of you, once per run.
/// Written on a card, the words go to each bot's chat it asks as the run's
/// message naming the card (unless the run asked that bot already), and
/// are asked from there.
pub fn ask(
    tx: &mut Tx<'_>,
    ids: &dyn IdGen,
    run: &Run,
    asks: &Asks,
    text: &str,
    said: Said<'_>,
) -> Result<(), StoreError> {
    let new_id = || ids.new_uuid().to_string();
    let text = match said {
        Said::InChannel { .. } => text.to_string(),
        Said::OnCard(card) => on_card(card, text),
    };
    for bot in &asks.bots {
        let (channel, message) = match said {
            Said::InChannel { message } => (run.channel.clone(), message.to_string()),
            Said::OnCard(_) => {
                if approvals::by_call(tx.conn(), &key(&run.id, bot))?.is_some() {
                    continue;
                }
                let (channel, message) = (bot_chat(bot), new_id());
                pass_on(tx, run, &channel, &message, &text)?;
                (channel, message)
            }
        };
        let ask = RunStartAsk::new(bot, &run.bot, &channel, run.number, &message, &text);
        requested(tx, ask, &run.id, &new_id())?;
    }
    if asks.you {
        let ask = MentionAsk::new(&run.bot, &run.channel, run.number, &text);
        crate::me::mentioned(tx, ask, &run.id, &new_id())?;
    }
    Ok(())
}

/// `run`'s words `text`, as its message `id` in `channel`.
fn pass_on(
    tx: &mut Tx<'_>,
    run: &Run,
    channel: &str,
    id: &str,
    text: &str,
) -> Result<(), StoreError> {
    messages::insert(
        tx,
        NewMessage {
            id,
            channel,
            author: &run.bot,
            author_kind: "bot",
            trust: "bot",
            text,
            run_id: Some(&run.id),
            reply: None,
            visibility: Visibility::All,
            approval: None,
        },
    )
    .map(drop)
}

/// Put a bot's request for work in Waiting: `ask.by`'s run `run_id`
/// mentioned `ask.bot`. Neither the ask nor its notice is about the run, so
/// the run goes on and ends as it would, and the ask outlives it.
fn requested(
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
