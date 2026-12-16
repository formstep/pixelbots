//! Answering a bot's request for work (spec §5.5, §7.5): `once` starts the
//! bot it asks, in the channel it was asked in, with your approval; `deny`
//! starts nothing. Approving checks again what starting needs: the factory
//! loads, the bot is still one of its bots and the channel is still there.
//! The approval is answered in the transaction that makes the run, so two
//! answers at once start one run.

use super::super::Failure;
use super::super::chat::check_channel;
use super::{find, info, redactor_for};
use crate::daemon::Daemon;
use crate::host::FactoryHost;
use crate::runs::{self, Start};
use forge_core::approval::{Resolution, RunStartAsk, YesNo};
use forge_core::authz::Authorization;
use forge_proto::{ApprovalInfo, code};
use forge_store::approvals::{self, Approval};
use std::sync::Arc;

pub(super) async fn answer(
    daemon: &Arc<Daemon>,
    host: &Arc<FactoryHost>,
    approval: &Approval,
    ask: &RunStartAsk,
    yes: YesNo,
) -> Result<ApprovalInfo, Failure> {
    let id = approval.id;
    if yes == YesNo::No {
        let resolution = Resolution::yes_no(YesNo::No);
        let answered = host
            .write(daemon.now_ms(), move |tx| {
                approvals::answer(tx, id, &resolution, "you")
            })
            .await?;
        let secrets = redactor_for(daemon, None).await;
        return Ok(info(&answered, None, &secrets));
    }
    let loaded = host
        .loaded()
        .map_err(|why| Failure::new(code::CONFLICT, format!("the factory can't be used: {why}")))?;
    if !loaded.factory.bots.contains_key(ask.bot.as_str()) {
        return Err(Failure::new(
            code::CONFLICT,
            format!(
                "{} isn't one of the factory's bots anymore, so it can't start; reject approval {id}",
                ask.bot
            ),
        ));
    }
    check_channel(&loaded.factory, &ask.channel)?;
    let start = Start {
        bot: &ask.bot,
        channel: &ask.channel,
        trigger_message: Some(&ask.message),
        authorization: Authorization::YouApproved,
        cards: &[],
        approved: Some(id),
    };
    runs::start(daemon, host, start).await?;
    let (answered, _) = find(host, u64::try_from(id).unwrap_or_default()).await?;
    let secrets = redactor_for(daemon, None).await;
    Ok(info(&answered, None, &secrets))
}
