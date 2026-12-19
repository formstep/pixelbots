//! Answering a change a bot proposed to one of its skills (spec §5.2):
//! accepting writes the proposed text as the skill's `SKILL.md`, only while
//! the file is still the one the change was made to, and rejecting changes
//! nothing. Before you answer, you may replace the text with your own
//! ([`edit`]), checked as the bot's was. The text is checked again when
//! it's written: no secret the run's project knows now, and front matter
//! that names the skill. Skills aren't guarded files: what Forge writes is
//! left uncommitted for you to commit, like any change to the factory's
//! Git repo.

use super::super::factory_edit::{self, Answering};
use super::super::{Failure, admitting, grant_scope, host};
use super::{diff_lines, find, info, redactor_for};
use crate::daemon::Daemon;
use crate::host::FactoryHost;
use crate::inside;
use crate::rpc::wire;
use crate::tools::skills::{check_text, sha256};
use forge_core::Slug;
use forge_core::approval::{
    ApprovalStatus, Ask, AskTarget, GrantScope, PermissionAsk, Resolution, SkillChangeAsk, YesNo,
};
use forge_core::config::MAX_SKILL;
use forge_core::diff::Change;
use forge_core::redact::Redactor;
use forge_proto::{ApprovalInfo, ApprovalResolveParams, ProposalEditParams, ProposalText, code};
use forge_store::approvals::Approval;
use forge_store::proposals::{self, Proposal};
use std::sync::Arc;

pub(super) async fn answer(
    daemon: &Arc<Daemon>,
    host: &Arc<FactoryHost>,
    approval: &Approval,
    ask: &SkillChangeAsk,
    p: &ApprovalResolveParams,
) -> Result<ApprovalInfo, Failure> {
    let id = approval.id;
    if p.command.is_some() {
        return Err(Failure::new(
            code::INVALID_PARAMS,
            "a skill change has no command; change its text with `proposal.edit`",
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
    let proposal = stored(host, id).await?;
    let skill = slug(ask)?;
    // Read under the lock: the text as you last edited it.
    let text = async {
        let now = stored(host, id).await?;
        check_text(&skill, &now.content, &secrets).map_err(|why| {
            Failure::new(
                code::CONFLICT,
                format!("the change can't be written: {why}"),
            )
        })?;
        Ok(now.content)
    };
    let answering = Answering { id, resolution };
    // The skill's own file, whatever the row says.
    factory_edit::rewrite_skill(daemon, host, &skill, &proposal.base_sha256, text, answering)
        .await?;
    // No run waits on it: the answer names none, so nothing follows one.
    let (answered, _) = find(host, wire(id)).await?;
    Ok(info(&answered, None, &secrets))
}

/// `proposal.get`: the text a skill change would write, to edit it, or the
/// one of a file a bot asks to write, to read it whole.
pub async fn text(
    daemon: &Daemon,
    p: forge_proto::ApprovalParams,
) -> Result<ProposalText, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let (approval, run) = find(&host, p.id).await?;
    let (file, content) = match &approval.ask {
        Ask::SkillChange(ask) => (ask.file(), stored(&host, approval.id).await?.content),
        Ask::Brief(ask) => (
            ask.file(),
            super::brief::stored(&host, approval.id).await?.content,
        ),
        Ask::Permission(PermissionAsk {
            target:
                AskTarget::File {
                    path,
                    write: Some(write),
                    ..
                },
            ..
        }) => (path.clone(), write.text.clone()),
        _ => {
            return Err(Failure::new(
                code::CONFLICT,
                format!("approval {} asks to write no text", p.id),
            ));
        }
    };
    let secrets = redactor_for(daemon, run.as_ref()).await;
    Ok(ProposalText {
        id: p.id,
        file: secrets.name(&file).into_owned(),
        content: secrets.redact(&content).into_owned(),
    })
}

/// `proposal.edit`: replace the text a skill change or a brief would
/// write with yours, checked as the bot's was; it still waits for your
/// answer.
pub async fn edit(daemon: &Arc<Daemon>, p: ProposalEditParams) -> Result<ApprovalInfo, Failure> {
    admitting(daemon)?;
    let host = host(daemon, p.factory.as_deref())?;
    let (approval, run) = find(&host, p.id).await?;
    if !matches!(approval.ask, Ask::SkillChange(_) | Ask::Brief(_)) {
        return Err(not_a_proposal(p.id));
    }
    if approval.status != ApprovalStatus::Pending {
        return Err(Failure::new(
            code::CONFLICT,
            format!("approval {} is already {}", p.id, approval.status),
        ));
    }
    let secrets = redactor_for(daemon, run.as_ref()).await;
    let checked = match &approval.ask {
        Ask::SkillChange(ask) => check_text(&slug(ask)?, &p.content, &secrets),
        _ => crate::tools::briefs::check_text(&p.content, &secrets),
    };
    checked.map_err(|why| {
        Failure::new(
            code::INVALID_PARAMS,
            format!("the text can't be kept: {why}"),
        )
    })?;
    let (id, content) = (approval.id, p.content);
    factory_edit::while_pending(daemon, &host, id, move |tx| {
        proposals::set_content(tx, id, &content)
    })
    .await?;
    let (edited, run) = find(&host, p.id).await?;
    let mut shown = info(&edited, run.as_ref(), &secrets);
    super::describe(&host, &mut shown, &edited.ask, &secrets).await;
    Ok(shown)
}

/// What a pending skill change would change in the file as it is now:
/// the diff, and whether the file changed since the change was made to it.
/// `asked` says which file: the one in `shown` is made out for reading.
pub(super) async fn describe(
    host: &FactoryHost,
    shown: &mut ApprovalInfo,
    asked: &SkillChangeAsk,
    secrets: &Redactor,
) {
    let forge_proto::Ask::SkillChange(ask) = &mut shown.ask else {
        return;
    };
    if shown.status != forge_proto::ApprovalStatus::Pending {
        return;
    }
    let id = crate::rpc::stored(shown.id);
    let Ok(proposal) = stored(host, id).await else {
        return;
    };
    let (root, rel, secrets) = (host.path.clone(), asked.file(), secrets.clone());
    // File work and a diff of up to two 64 KB texts: off the async threads.
    let described = tokio::task::spawn_blocking(move || {
        let now = inside::read(&root, &rel, MAX_SKILL).ok();
        let stale = now.as_deref().map(sha256).as_deref() != Some(proposal.base_sha256.as_str());
        let old = now.as_deref().unwrap_or_default();
        (stale, Change::between(old, &proposal.content, &secrets))
    })
    .await;
    if let Ok((stale, change)) = described {
        (ask.stale, ask.diff, ask.more) = (stale, diff_lines(&change), change.more());
    }
}

async fn stored(host: &FactoryHost, id: i64) -> Result<Proposal, Failure> {
    host.store
        .read(move |c| proposals::by_approval(c, id))
        .await?
        .ok_or_else(|| {
            Failure::new(
                code::INTERNAL,
                format!("approval {id} is a skill change with no proposal stored"),
            )
        })
}

fn slug(ask: &SkillChangeAsk) -> Result<Slug, Failure> {
    Slug::new(&ask.skill)
        .map_err(|e| Failure::new(code::INTERNAL, format!("the proposal's skill: {e}")))
}

fn not_a_proposal(id: u64) -> Failure {
    Failure::new(
        code::CONFLICT,
        format!(
            "approval {id} isn't a skill change or a brief; only a proposed text can be edited"
        ),
    )
}
