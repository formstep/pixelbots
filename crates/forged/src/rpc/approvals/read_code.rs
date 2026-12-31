//! Answering whether a new factory's lead may read your code (spec §8.4,
//! §13.1): `once` keeps that it may on this Mac, for reading and nothing
//! else; `deny` keeps nothing, so the lead asks as it needs to read. Either
//! starts the lead, unless you wrote to it before you answered.

use super::super::Failure;
use super::{info, name_shown, redactor_for};
use crate::daemon::Daemon;
use crate::first_run::FirstRun;
use crate::host::{FactoryHost, post_approval_notice};
use crate::runs;
use forge_core::approval::{Notice, ReadCodeAsk, Resolution, YesNo};
use forge_core::chat::LEAD_CHAT;
use forge_core::redact::Redactor;
use forge_proto::ApprovalInfo;
use forge_store::StoreError;
use forge_store::approvals::{self, Approval};
use std::sync::Arc;

pub(super) async fn answer(
    daemon: &Arc<Daemon>,
    host: &Arc<FactoryHost>,
    approval: &Approval,
    ask: &ReadCodeAsk,
    yes: YesNo,
) -> Result<ApprovalInfo, Failure> {
    let loaded = crate::rpc::loaded(host)?;
    let first = FirstRun::new(daemon, host, loaded, yes).await;
    let (id, text) = (approval.id, answered(ask, yes));
    let notice_id = daemon.ids.new_uuid().to_string();
    let (kept, queued) = host
        .write(daemon.now_ms(), move |tx| {
            let kept = approvals::answer(tx, id, &Resolution::yes_no(yes), "you")?;
            let about = Notice::Answers { id };
            post_approval_notice(tx, &notice_id, LEAD_CHAT, &text, None, "factory", &about)?;
            Ok::<_, StoreError>((kept, first.queue(tx, &notice_id)?))
        })
        .await?;
    // Only once your answer is kept: another that came first grants nothing.
    let granted = match yes {
        YesNo::Yes => host.local.grant_all(&ask.bot, ReadCodeAsk::grants()),
        YesNo::No => Ok(()),
    };
    if let Some(run) = queued {
        runs::spawn(Arc::clone(daemon), Arc::clone(host), run);
    }
    granted.map_err(|e| {
        Failure::internal(format!(
            "your yes is stored, but not that {} may read on this Mac (local.toml: {e}); it asks \
             you as it reads",
            ask.bot
        ))
    })?;
    let secrets = redactor_for(daemon, None).await;
    Ok(info(&kept, None, &secrets))
}

pub(super) fn shown(ask: &ReadCodeAsk, secrets: &Redactor) -> forge_proto::ReadCodeAsk {
    forge_proto::ReadCodeAsk {
        bot: name_shown(ask.bot.as_str(), secrets),
        folder: name_shown(&ask.folder, secrets),
    }
}

/// The notice that records your answer.
fn answered(ask: &ReadCodeAsk, yes: YesNo) -> String {
    let lead = &ask.bot;
    match yes {
        YesNo::Yes => format!("You said yes: {lead} may read your code."),
        YesNo::No => format!("You said not now: {lead} asks before it reads any code."),
    }
}
