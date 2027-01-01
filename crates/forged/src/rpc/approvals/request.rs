//! Answering a bot's request for work (spec §5.5, §7.5): `once` starts the
//! bot it asks, in the chat or on the card it was asked on, with your
//! approval; `deny` starts nothing. Approving checks again what starting
//! needs: the factory loads, the bot is still one of its bots and the
//! chat or the card is still there.
//! The approval is answered in the transaction that makes the run, so two
//! answers at once start one run.

use super::super::Failure;
use super::super::chat::place;
use super::{find, info, redactor_for};
use crate::daemon::Daemon;
use crate::host::FactoryHost;
use crate::rpc::wire;
use crate::runs::{self, Approved, Start};
use forge_core::approval::{Resolution, RunStartAsk, Via, YesNo};
use forge_core::authz::Authorization;
use forge_core::run::RunMode;
use forge_proto::{ApprovalInfo, AskedFolder, code};
use forge_store::approvals::{self, Approval};
use std::sync::Arc;

/// What a run start would start, as a confirm line says it: the model the
/// bot runs on, the project it's for and the folder it works in, as they
/// are now. A project that can't be read is left out.
pub(super) async fn describe(
    daemon: &Daemon,
    host: &FactoryHost,
    shown: &mut ApprovalInfo,
    asked: &RunStartAsk,
) {
    let forge_proto::Ask::RunStart(ask) = &mut shown.ask else {
        return;
    };
    if let Ok(loaded) = host.loaded()
        && let Some(bot) = loaded.factory.bots.get(asked.bot.as_str())
    {
        ask.model = match crate::models::for_run(daemon, &host.id, asked.bot.as_str()).await {
            Ok(selected) => selected.or_else(|| crate::context::model(&loaded.factory, bot)),
            Err(e) => {
                tracing::error!(error = %e, "a bot's request's model can't be read");
                None
            }
        };
    }
    let (places, channel) = (host.workplaces(), asked.channel.clone());
    let read = move |c: &forge_store::Connection| {
        let project = places.asked_in(c, &channel)?;
        Ok((project, places))
    };
    match host.store.read(read).await {
        Ok((project, places)) => {
            let folder = places
                .projects()
                .get(&project)
                .and_then(|p| p.folder.as_ref());
            ask.folder = folder.map(|name| AskedFolder {
                name: name.to_string(),
                linked: places.linked(name).is_some(),
            });
            ask.project = Some(project);
        }
        Err(e) => tracing::error!(error = %e, "a bot's request's project can't be read"),
    }
}

pub(super) async fn answer(
    daemon: &Arc<Daemon>,
    host: &Arc<FactoryHost>,
    approval: &Approval,
    ask: &RunStartAsk,
    (yes, via): (YesNo, Option<Via>),
) -> Result<ApprovalInfo, Failure> {
    let id = approval.id;
    if yes == YesNo::No {
        let resolution = Resolution::yes_no(YesNo::No);
        let answered = host
            .write(daemon.now_ms(), move |tx| {
                approvals::answer_from(tx, id, &resolution, via.as_ref())
            })
            .await?;
        daemon.quieter.notify_one();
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
    place(host, &loaded.factory, &host.projects(), &ask.channel).await?;
    let start = Start {
        bot: &ask.bot,
        mode: RunMode::Interactive,
        channel: &ask.channel,
        message: &ask.message,
        authorization: Authorization::YouApproved,
        approved: Some(Approved {
            id,
            via: via.as_ref(),
        }),
    };
    runs::start(daemon, host, start).await?;
    let (answered, _) = find(host, wire(id)).await?;
    let secrets = redactor_for(daemon, None).await;
    Ok(info(&answered, None, &secrets))
}
