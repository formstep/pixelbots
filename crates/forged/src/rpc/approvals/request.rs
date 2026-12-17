//! Answering a bot's request for work (spec §5.5, §7.5): `once` starts the
//! bot it asks, in the channel it was asked in, with your approval; `deny`
//! starts nothing. Approving checks again what starting needs: the factory
//! loads, the bot is still one of its bots and the channel is still there.
//! The approval is answered in the transaction that makes the run, so two
//! answers at once start one run.

use super::super::Failure;
use super::super::chat::check_channel;
use super::{as_shown, find, info, redactor_for};
use crate::daemon::Daemon;
use crate::host::FactoryHost;
use crate::rpc::wire;
use crate::runs::{self, Start};
use forge_core::approval::{Ask, Resolution, RunStartAsk, YesNo};
use forge_core::authz::Authorization;
use forge_core::redact::Redactor;
use forge_core::text::Lines;
use forge_proto::{ApprovalInfo, code};
use forge_store::approvals::{self, Approval};
use forge_store::messages;
use std::sync::Arc;

/// What a run start would start, as a confirm line says it: the model the
/// bot runs on and the project whose checkout it works in, as they are now.
/// While it waits for you, it says the whole message: the ask keeps the
/// start of it, and the bot it starts reads all of it.
pub(super) async fn describe(
    host: &FactoryHost,
    shown: &mut ApprovalInfo,
    asked: &Ask,
    secrets: &Redactor,
) {
    let (forge_proto::Ask::RunStart(ask), Ask::RunStart(stored)) = (&mut shown.ask, asked) else {
        return;
    };
    if shown.status == forge_proto::ApprovalStatus::Pending {
        let id = stored.message.clone();
        if let Ok(Some(message)) = host.store.read(move |c| messages::get(c, &id)).await {
            ask.text = as_shown(&message.text, Lines::Many, secrets);
        }
    }
    if let Ok(loaded) = host.loaded()
        && let Some(bot) = loaded.factory.bots.get(ask.bot.as_str())
    {
        ask.model = crate::context::model(&loaded.factory, bot);
    }
    ask.project = host.local.default_project().map(|p| p.id.to_string());
}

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
    let loaded = crate::rpc::loaded(host)?;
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
    let (answered, _) = find(host, wire(id)).await?;
    let secrets = redactor_for(daemon, None).await;
    Ok(info(&answered, None, &secrets))
}
