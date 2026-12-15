//! `approval.*`: what waits on you, and your answers (spec §8.4).
//!
//! An answer is checked before it's stored: an edited command must parse
//! and must not contain anything the bot may never run, and an `always`
//! answer needs rules that say what it allows. The run then goes on by
//! itself; it checks the call again before running it.

mod budget;
mod trust;

use super::{Failure, admitting, host};
use crate::asks::{self, Resolution};
use crate::daemon::Daemon;
use crate::host::{FactoryHost, post_notice_as};
use crate::permits;
use crate::redaction;
use crate::tools::command::{self, Check};
use forge_core::Slug;
use forge_core::approval::{ApprovalKind, ApprovalStatus};
use forge_core::command::parse;
use forge_core::permissions::{Grant, Mode};
use forge_core::redact::Redactor;
use forge_core::run::{FileOp, RunStatus};
use forge_proto::{
    ApprovalInfo, ApprovalListParams, ApprovalParams, ApprovalResolveParams, BudgetAsk, GrantScope,
    PermissionAsk, TrustAsk, code,
};
use forge_store::approvals::{self, Approval, NewApproval};
use forge_store::{run_grants, runs};
use serde_json::json;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

pub async fn list(daemon: &Daemon, p: ApprovalListParams) -> Result<Vec<ApprovalInfo>, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let (all, limit) = (p.all, p.limit.min(500));
    let found = host
        .store
        .read(move |c| {
            let found = if all {
                approvals::recent(c, limit)?
            } else {
                approvals::with_status(c, ApprovalStatus::Pending, limit)?
            };
            found
                .into_iter()
                .map(|a| {
                    let run = a.run_id.as_deref().map(|id| runs::get(c, id)).transpose()?;
                    Ok((a, run.flatten()))
                })
                .collect::<forge_store::Result<Vec<_>>>()
        })
        .await?;
    // One redactor per project the asks' runs work in.
    let mut redactors: BTreeMap<Option<String>, Redactor> = BTreeMap::new();
    let mut shown = Vec::with_capacity(found.len());
    for (a, run) in &found {
        let root = run.as_ref().and_then(|r| r.workspace_path.clone());
        if !redactors.contains_key(&root) {
            let secrets = redactor_for(daemon, run.as_ref()).await;
            redactors.insert(root.clone(), secrets);
        }
        shown.push(info(a, run.as_ref(), &redactors[&root]));
    }
    Ok(shown)
}

pub async fn get(daemon: &Daemon, p: ApprovalParams) -> Result<ApprovalInfo, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let (a, run) = find(&host, p.id).await?;
    let secrets = redactor_for(daemon, run.as_ref()).await;
    Ok(info(&a, run.as_ref(), &secrets))
}

/// The redactor for what a run's ask shows: with the `.env` values of the
/// project it works in (spec §16.2), like its notices.
pub(super) async fn redactor_for(daemon: &Daemon, run: Option<&runs::Run>) -> Redactor {
    let root = run.and_then(|r| r.workspace_path.as_deref()).map(Path::new);
    redaction::redactor(daemon, root).await
}

/// Answer an ask. The run that waits for it goes on by itself.
pub async fn resolve(
    daemon: &Arc<Daemon>,
    p: ApprovalResolveParams,
) -> Result<ApprovalInfo, Failure> {
    admitting(daemon)?;
    let host = host(daemon, p.factory.as_deref())?;
    let (approval, run) = find(&host, p.id).await?;
    if !matches!(
        approval.kind,
        ApprovalKind::Permission | ApprovalKind::Budget | ApprovalKind::Trust
    ) {
        return Err(Failure::new(
            code::CONFLICT,
            format!(
                "approval {} is a {} ask; it can't be answered here yet",
                p.id, approval.kind
            ),
        ));
    }
    if approval.status != ApprovalStatus::Pending {
        return Err(Failure::new(
            code::CONFLICT,
            format!("approval {} is already {}", p.id, approval.status),
        ));
    }
    if approval.kind == ApprovalKind::Trust {
        return trust::resolve(daemon, &host, &approval, &p).await;
    }
    let Some(run) = run.filter(|r| r.status == RunStatus::Waiting) else {
        return Err(Failure::new(
            code::CONFLICT,
            format!("the run that asked approval {} isn't waiting anymore", p.id),
        ));
    };
    if approval.kind == ApprovalKind::Budget {
        return budget::resolve(daemon, &host, &approval, &run, &p).await;
    }
    let ask: PermissionAsk = serde_json::from_str(&approval.payload)
        .map_err(|e| Failure::new(code::INTERNAL, format!("the ask can't be read: {e}")))?;
    let bot = Slug::new(&run.bot)
        .map_err(|e| Failure::new(code::INTERNAL, format!("the run's bot: {e}")))?;

    let secrets = redactor_for(daemon, Some(&run)).await;
    let resolution = check_answer(&host, &run, &ask, &p, &secrets).await?;
    let grants = grants(&ask, &resolution)?;

    let stored = serde_json::to_string(&resolution)
        .map_err(|e| Failure::new(code::INTERNAL, e.to_string()))?;
    let status = if resolution.answer == GrantScope::Deny {
        ApprovalStatus::Rejected
    } else {
        ApprovalStatus::Approved
    };
    let run_grants: Vec<String> = match resolution.answer {
        GrantScope::Run | GrantScope::Team => grants
            .iter()
            .map(serde_json::to_string)
            .collect::<Result<_, _>>()
            .map_err(|e| Failure::new(code::INTERNAL, e.to_string()))?,
        _ => Vec::new(),
    };
    let proposal = (resolution.answer == GrantScope::Team).then(|| {
        json!({
            "kind": "permission",
            "bot": run.bot,
            "file": format!("bots/{}/bot.toml", run.bot),
            "rules": resolution.rules,
            "mode": "always",
            "from_approval": approval.id,
        })
        .to_string()
    });
    // It quotes the bot's command: shown without secrets, with bot trust.
    let notice = secrets
        .redact(&asks::answered(&run.bot, &ask, &resolution))
        .into_owned();
    let answer = Answer {
        status,
        stored,
        run_grants,
        proposal,
        notice,
    };
    let (answered, waiting) = store_answer(daemon, &host, &approval, &run, answer).await?;
    // Your grants on this Mac are kept only once the answer is: one that
    // was refused (another answer came first) must grant nothing.
    let kept = if resolution.answer == GrantScope::Mac {
        grants
            .iter()
            .try_for_each(|g| host.local.grant(&bot, g.clone()))
    } else {
        Ok(())
    };
    // Always a new task: the one that asked may still be ending, and its
    // untrack won't remove this one.
    crate::runs::spawn(Arc::clone(daemon), Arc::clone(&host), waiting.clone());
    kept.map_err(|e| {
        Failure::new(
            code::INTERNAL,
            format!(
                "approval {} is answered, but the grant on this Mac couldn't be saved \
                 (local.toml: {e}); the run will ask again next time",
                p.id
            ),
        )
    })?;
    Ok(info(&answered, Some(&waiting), &secrets))
}

/// An answer ready to store.
struct Answer {
    status: ApprovalStatus,
    /// The resolution, as JSON.
    stored: String,
    /// Grants for the run, as JSON.
    run_grants: Vec<String>,
    /// A proposal to the team, as JSON.
    proposal: Option<String>,
    /// What the run's channel is told.
    notice: String,
}

/// Store an answer, its run grants and its proposal, and say so in the
/// run's channel, in one transaction, if the run still waits.
async fn store_answer(
    daemon: &Daemon,
    host: &FactoryHost,
    approval: &Approval,
    run: &runs::Run,
    answer: Answer,
) -> Result<(Approval, runs::Run), Failure> {
    let Answer {
        status,
        stored,
        run_grants,
        proposal,
        notice,
    } = answer;
    let notice_id = daemon.ids.new_uuid().to_string();
    let (id, run_id, channel, subject) = (
        approval.id,
        run.id.clone(),
        run.channel.clone(),
        format!("run:{}", run.number),
    );
    let requested_by = run.bot.clone();
    Ok(host
        .write(daemon.now_ms(), move |tx| {
            // Checked again inside the transaction: the run may have been
            // cancelled since.
            let waiting = runs::get(tx.conn(), &run_id)?
                .filter(|r| r.status == RunStatus::Waiting)
                .ok_or_else(|| {
                    forge_store::StoreError::Conflict(
                        "the run that asked isn't waiting anymore".into(),
                    )
                })?;
            let answered = approvals::resolve(tx, id, status, &stored, "you")?;
            for g in &run_grants {
                run_grants::add(tx, &run_id, &subject, g)?;
            }
            if let Some(payload) = &proposal {
                approvals::ask(
                    tx,
                    NewApproval {
                        kind: ApprovalKind::Proposal,
                        run_id: Some(&run_id),
                        call_key: None,
                        requested_by: &requested_by,
                        channel: Some(&channel),
                        payload,
                    },
                )?;
            }
            post_notice_as(tx, &notice_id, &channel, &notice, Some(&run_id), "bot")?;
            Ok((answered, waiting))
        })
        .await?)
}

/// Check an answer against what was asked and the rules in force now.
async fn check_answer(
    host: &Arc<FactoryHost>,
    run: &runs::Run,
    ask: &PermissionAsk,
    p: &ApprovalResolveParams,
    secrets: &Redactor,
) -> Result<Resolution, Failure> {
    let edited = p
        .command
        .as_deref()
        .map(str::trim)
        .filter(|c| !c.is_empty());
    let line = match (edited, ask.command.as_deref()) {
        (Some(_), None) => {
            return Err(Failure::new(
                code::INVALID_PARAMS,
                "only a command can be edited",
            ));
        }
        (Some(edited), Some(_)) => Some(parse(edited).map_err(|e| {
            Failure::new(
                code::INVALID_PARAMS,
                format!("the edited command can't be run: {e}"),
            )
        })?),
        (None, Some(original)) => Some(parse(original).map_err(|e| {
            Failure::new(
                code::INTERNAL,
                format!("the asked command can't be read: {e}"),
            )
        })?),
        (None, None) => None,
    };
    // What an `always` answer keeps, checked against the rules in force
    // now: a factory policy that asks each time, or a command no rule can
    // say, leaves only once or deny.
    let loaded = host
        .loaded()
        .map_err(|e| Failure::new(code::CONFLICT, format!("the factory can't be used: {e}")))?;
    let in_force = permits::for_run(host, &loaded.factory, run).await?;
    let file_op = ask.file_op.as_deref().and_then(FileOp::parse);
    let asking = match &line {
        None => Vec::new(),
        Some(line) => match command::check(line, &in_force).0 {
            Check::Deny(why) if p.answer != GrantScope::Deny => {
                return Err(Failure::new(
                    code::CONFLICT,
                    why.replace("; nothing was run.", "; it can't be allowed."),
                ));
            }
            Check::Ask(asking) => asking,
            Check::Allow | Check::Deny(_) => Vec::new(),
        },
    };
    let keeps = matches!(
        p.answer,
        GrantScope::Run | GrantScope::Mac | GrantScope::Team
    );
    let rules = if keeps {
        asks::keepable(line.as_ref(), file_op, &asking, &in_force, secrets).map_err(|why| {
            Failure::new(code::CONFLICT, format!("{why}; allow it once or deny it"))
        })?
    } else {
        Vec::new()
    };
    Ok(Resolution {
        answer: p.answer,
        command: edited.map(String::from),
        rules,
    })
}

/// The grants an answer gives: always-rules for run, Mac and team answers.
fn grants(ask: &PermissionAsk, resolution: &Resolution) -> Result<Vec<Grant>, Failure> {
    if !matches!(
        resolution.answer,
        GrantScope::Run | GrantScope::Mac | GrantScope::Team
    ) {
        return Ok(Vec::new());
    }
    if ask.command.is_none() {
        let op = ask
            .file_op
            .as_deref()
            .and_then(FileOp::parse)
            .ok_or_else(|| Failure::new(code::INTERNAL, "the ask names no file action"))?;
        return Ok(vec![Grant::Files {
            op,
            mode: Mode::Always,
        }]);
    }
    Ok(resolution
        .rules
        .iter()
        .map(|rule| Grant::Command {
            rule: rule.clone(),
            mode: Mode::Always,
        })
        .collect())
}

async fn find(host: &FactoryHost, id: u64) -> Result<(Approval, Option<runs::Run>), Failure> {
    let n = i64::try_from(id).unwrap_or(i64::MAX);
    host.store
        .read(move |c| {
            let Some(a) = approvals::get(c, n)? else {
                return Ok(None);
            };
            let run = a.run_id.as_deref().map(|id| runs::get(c, id)).transpose()?;
            Ok(Some((a, run.flatten())))
        })
        .await?
        .ok_or_else(|| Failure::new(code::NOT_FOUND, format!("there's no approval {id}")))
}

/// An approval as clients see it: what a bot wrote is shown with secrets
/// removed (spec §16.2).
fn info(a: &Approval, run: Option<&runs::Run>, secrets: &Redactor) -> ApprovalInfo {
    let answer = a
        .resolution
        .as_deref()
        .and_then(|r| serde_json::from_str::<Resolution>(r).ok())
        .map(|r| r.answer);
    ApprovalInfo {
        id: u64::try_from(a.id).unwrap_or_default(),
        kind: super::approval_kind(a.kind),
        status: super::approval_status(a.status),
        run: run.and_then(|r| u64::try_from(r.number).ok()),
        requested_by: a.requested_by.clone(),
        channel: a.channel.clone(),
        permission: (a.kind == ApprovalKind::Permission)
            .then(|| serde_json::from_str::<PermissionAsk>(&a.payload).ok())
            .flatten()
            .map(|p| redacted(p, secrets)),
        budget: (a.kind == ApprovalKind::Budget)
            .then(|| serde_json::from_str::<BudgetAsk>(&a.payload).ok())
            .flatten(),
        trust: (a.kind == ApprovalKind::Trust)
            .then(|| serde_json::from_str::<TrustAsk>(&a.payload).ok())
            .flatten(),
        answer,
        created_at_ms: a.created_at_ms,
    }
}

/// An ask with what a bot wrote cleared of secrets.
fn redacted(p: PermissionAsk, secrets: &Redactor) -> PermissionAsk {
    let clear = |t: &str| secrets.redact(t).into_owned();
    PermissionAsk {
        command: p.command.as_deref().map(clear),
        asking: p.asking.iter().map(|a| clear(a)).collect(),
        path: p.path.as_deref().map(clear),
        reason: p.reason.as_deref().map(clear),
        ..p
    }
}
