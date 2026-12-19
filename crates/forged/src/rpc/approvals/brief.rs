//! Answering a brief a bot proposed (ADR 19): accepting makes
//! `knowledge/briefs/<name>.md` with the proposed text, as you may have
//! edited it, only while no file has that name; rejecting changes nothing.
//! The text is checked again as it's written: no secret the run's project
//! knows now. The file is left uncommitted, for you to commit.

use super::super::factory_edit::{self, Answering};
use super::super::{Failure, grant_scope};
use super::{diff_lines, find, info, redactor_for};
use crate::daemon::Daemon;
use crate::host::FactoryHost;
use crate::rpc::wire;
use crate::tools::briefs::{check_text, free, written};
use forge_core::Slug;
use forge_core::approval::{BriefAsk, GrantScope, Resolution, YesNo, brief_file};
use forge_core::diff::Change;
use forge_core::redact::Redactor;
use forge_proto::{ApprovalInfo, ApprovalResolveParams, code};
use forge_store::approvals::Approval;
use forge_store::proposals::{self, Proposal};
use std::sync::Arc;

pub(super) async fn answer(
    daemon: &Arc<Daemon>,
    host: &Arc<FactoryHost>,
    approval: &Approval,
    ask: &BriefAsk,
    p: &ApprovalResolveParams,
) -> Result<ApprovalInfo, Failure> {
    let id = approval.id;
    if p.command.is_some() {
        return Err(Failure::new(
            code::INVALID_PARAMS,
            "a brief has no command; change its text with `proposal.edit`",
        ));
    }
    let answer = match grant_scope(p.answer) {
        GrantScope::Once => YesNo::Yes,
        GrantScope::Deny => YesNo::No,
        GrantScope::Run | GrantScope::Mac | GrantScope::Team => {
            return Err(Failure::new(
                code::CONFLICT,
                "a proposal is answered `once` (accept it) or `deny` (reject it)",
            ));
        }
    };
    let (_, run) = find(host, wire(id)).await?;
    let secrets = redactor_for(daemon, run.as_ref()).await;
    let resolution = Resolution::yes_no(answer);
    if answer == YesNo::No {
        let answered = factory_edit::answer(daemon, host, id, resolution).await?;
        return Ok(info(&answered, None, &secrets));
    }
    let name = slug(ask)?;
    // Read under the lock: the text as you last edited it.
    let text = async {
        let now = stored(host, id).await?;
        check_text(&now.content, &secrets).map_err(|why| {
            Failure::new(code::CONFLICT, format!("the brief can't be written: {why}"))
        })?;
        Ok(now.content)
    };
    factory_edit::make_brief(daemon, host, &name, text, Answering { id, resolution }).await?;
    let (answered, _) = find(host, wire(id)).await?;
    Ok(info(&answered, None, &secrets))
}

/// What a pending brief would write: its text, as lines added, and
/// whether a file has its name now (one with its text already is it,
/// written before its answer was).
pub(super) async fn describe(
    host: &FactoryHost,
    shown: &mut ApprovalInfo,
    asked: &BriefAsk,
    secrets: &Redactor,
) {
    let forge_proto::Ask::Brief(ask) = &mut shown.ask else {
        return;
    };
    if shown.status != forge_proto::ApprovalStatus::Pending {
        return;
    }
    let id = crate::rpc::stored(shown.id);
    let (Ok(proposal), Ok(name)) = (stored(host, id).await, slug(asked)) else {
        return;
    };
    let (root, secrets) = (host.path.clone(), secrets.clone());
    let described = tokio::task::spawn_blocking(move || {
        let file = brief_file(name.as_str());
        let taken = free(&root, &name).is_err() && !written(&root, &file, &proposal.content);
        (taken, Change::between("", &proposal.content, &secrets))
    })
    .await;
    if let Ok((taken, change)) = described {
        (ask.stale, ask.diff, ask.more) = (taken, diff_lines(&change), change.more());
    }
}

pub(super) async fn stored(host: &FactoryHost, id: i64) -> Result<Proposal, Failure> {
    host.store
        .read(move |c| proposals::by_approval(c, id))
        .await?
        .ok_or_else(|| {
            Failure::new(
                code::INTERNAL,
                format!("approval {id} is a brief with no proposal stored"),
            )
        })
}

fn slug(ask: &BriefAsk) -> Result<Slug, Failure> {
    Slug::new(&ask.name)
        .map_err(|e| Failure::new(code::INTERNAL, format!("the proposal's name: {e}")))
}
