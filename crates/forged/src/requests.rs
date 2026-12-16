//! Requests for work from one bot to another (spec §5.5, §6.2): an `@bot`
//! a bot writes starts nothing by itself. It waits for you as a run-start
//! approval, once per run and bot however often the run mentions it, with a
//! notice in the channel where it was written. Approving it starts the bot
//! with your approval (spec §7.5, `rpc/approvals/request.rs`).

use crate::host::post_approval_notice;
use forge_core::approval::{Ask, Notice, RunStartAsk};
use forge_store::approvals::{self, NewApproval};
use forge_store::{StoreError, Tx};

/// Put a bot's request for work in Waiting: `ask.by`'s run `run_id`
/// mentioned `ask.bot`. Neither the ask nor its notice is about the run, so
/// the run goes on and ends as it would, and the ask outlives it.
pub fn requested(
    tx: &mut Tx<'_>,
    ask: RunStartAsk,
    run_id: &str,
    notice_id: &str,
) -> Result<(), StoreError> {
    let key = format!("start:{run_id}:{}", ask.bot);
    if approvals::by_call(tx.conn(), &key)?.is_some() {
        return Ok(());
    }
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
