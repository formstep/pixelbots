//! Answering a bot's request for work (spec §5.5, §7.5): `once` starts the
//! bot it asks, in the channel or on the card it was asked on, with your
//! approval; `deny` starts nothing. Approving checks again what starting
//! needs: the factory loads, the bot is still one of its bots and the
//! channel or the card is still there.
//! The approval is answered in the transaction that makes the run, so two
//! answers at once start one run.

use super::super::Failure;
use super::super::chat::place;
use super::{find, info, redactor_for};
use crate::daemon::Daemon;
use crate::host::FactoryHost;
use crate::rpc::wire;
use crate::runs::{self, Start};
use forge_core::approval::{Resolution, RunStartAsk, YesNo};
use forge_core::authz::Authorization;
use forge_core::chat::Place;
use forge_core::run::RunMode;
use forge_proto::{ApprovalInfo, code};
use forge_store::approvals::{self, Approval};
use std::sync::Arc;

/// What a run start would start, as a confirm line says it: the model the
/// bot runs on and the project whose checkout it works in, as they are now.
pub(super) async fn describe(host: &FactoryHost, shown: &mut ApprovalInfo, asked: &RunStartAsk) {
    let forge_proto::Ask::RunStart(ask) = &mut shown.ask else {
        return;
    };
    if let Ok(loaded) = host.loaded()
        && let Some(bot) = loaded.factory.bots.get(asked.bot.as_str())
    {
        ask.model = crate::context::model(&loaded.factory, bot);
    }
    let on: Vec<i64> = Place::card_of(&asked.channel).into_iter().collect();
    let elsewhere = match runs::would_work(host, &asked.bot, RunMode::Interactive, &on).await {
        Ok(would) => would.project,
        Err(e) => {
            tracing::error!(error = %e, "where a bot's request would work can't be read");
            None
        }
    };
    let project = elsewhere.or_else(|| host.local.default_project().map(|p| p.id));
    ask.project = project.map(|id| id.to_string());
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
    place(host, &loaded.factory, &ask.channel).await?;
    let on: Vec<i64> = Place::card_of(&ask.channel).into_iter().collect();
    let start = Start {
        bot: &ask.bot,
        mode: RunMode::Interactive,
        channel: &ask.channel,
        trigger_message: Some(&ask.message),
        authorization: Authorization::YouApproved,
        cards: &on,
        approved: Some(id),
    };
    runs::start(daemon, host, start).await?;
    let (answered, _) = find(host, wire(id)).await?;
    let secrets = redactor_for(daemon, None).await;
    Ok(info(&answered, None, &secrets))
}
