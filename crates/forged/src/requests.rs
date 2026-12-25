//! Requests for work from one bot to another (spec §5.5, §6.2): an `@bot`
//! a bot writes starts nothing by itself. It waits for you as a run-start
//! approval, once per run and bot however often the run mentions it, with a
//! notice where it was written: in a channel, a bot's chat or on a card.
//! Approving it starts the bot there with your approval (spec §7.5,
//! `rpc/approvals/request.rs`).

use crate::host::post_approval_notice;
use forge_core::approval::{Ask, MentionAsk, Notice, RunStartAsk};
use forge_core::chat::Asked;
use forge_core::ids::IdGen;
use forge_store::approvals::{self, NewApproval};
use forge_store::messages::Message;
use forge_store::runs::Run;
use forge_store::{StoreError, Tx, runs};

/// Put what `run`'s message `said` asks in Waiting, in the caller's
/// transaction, which writes it (spec §5.5, §6.2): a request for each bot
/// in `asks`, once per run and bot, and a mention of you, once per run.
pub fn ask(
    tx: &mut Tx<'_>,
    ids: &dyn IdGen,
    run: &Run,
    asks: &Asked,
    said: &Message,
) -> Result<(), StoreError> {
    let new_id = || ids.new_uuid().to_string();
    let Message {
        id, channel, text, ..
    } = said;
    for bot in &asks.bots {
        let ask = RunStartAsk::new(bot, &run.bot, channel, run.number, id, text);
        requested(tx, ask, &run.id, &new_id())?;
    }
    if asks.you {
        let ask = MentionAsk {
            bot: run.bot.clone(),
            channel: channel.clone(),
            run: run.number,
            text: text.clone(),
            message: Some(id.clone()),
            tainted: false,
        };
        crate::me::mentioned(tx, ask, &run.id, &new_id())?;
    }
    Ok(())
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
    let key = format!("start:{run_id}:{}", ask.bot);
    if approvals::by_call(tx.conn(), &key)?.is_some() {
        return Ok(());
    }
    // Read with the ask, so a taint that lands first is shown.
    ask.tainted = runs::tainted(tx.conn(), run_id)?;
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
