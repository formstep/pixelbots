//! `approval.*`: what waits on you, and your answers (spec §8.4).
//!
//! Every answer goes through [`resolve`]: the ask must still be pending,
//! then its kind decides who takes the answer. A permission answer is
//! checked before it's stored (an edited command must parse and must not
//! contain anything the bot may never run; an `always` answer needs rules
//! that say what it allows); a budget, trust, mention or run-start ask is
//! answered yes or no, and so is a proposal, whose text you may edit first
//! if it's a skill change (`proposal.edit`).
//! The run then goes on by itself, checking the call again before running
//! it.

mod budget;
mod mcp_tools;
mod mention;
mod permission;
mod proposal;
mod request;
pub(super) mod skill;
mod trust;

use super::{Failure, admitting, host};
use crate::daemon::Daemon;
use crate::host::FactoryHost;
use crate::redaction;
use crate::rpc::{stored, wire};
use forge_core::approval::{ApprovalStatus, Ask, AskTarget, Keep, PermissionAsk, YesNo};
use forge_core::redact::Redactor;
use forge_core::run::RunStatus;
use forge_core::text::marked;
use forge_proto::{ApprovalInfo, ApprovalListParams, ApprovalParams, ApprovalResolveParams, code};
use forge_store::approvals::{self, Approval};
use forge_store::runs;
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
        let mut one = info(a, run.as_ref(), &redactors[&root]);
        request::describe(&host, &mut one);
        skill::describe(&host, &mut one, &redactors[&root]).await;
        shown.push(one);
    }
    Ok(shown)
}

pub async fn get(daemon: &Daemon, p: ApprovalParams) -> Result<ApprovalInfo, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let (a, run) = find(&host, p.id).await?;
    let secrets = redactor_for(daemon, run.as_ref()).await;
    let mut shown = info(&a, run.as_ref(), &secrets);
    request::describe(&host, &mut shown);
    skill::describe(&host, &mut shown, &secrets).await;
    Ok(shown)
}

/// Answer an ask. The run that waits for it goes on by itself.
pub async fn resolve(
    daemon: &Arc<Daemon>,
    p: ApprovalResolveParams,
) -> Result<ApprovalInfo, Failure> {
    admitting(daemon)?;
    let host = host(daemon, p.factory.as_deref())?;
    let (approval, run) = find(&host, p.id).await?;
    if approval.status != ApprovalStatus::Pending {
        return Err(Failure::new(
            code::CONFLICT,
            format!("approval {} is already {}", p.id, approval.status),
        ));
    }
    match &approval.ask {
        Ask::Permission(ask) => {
            let run = waiting(run, p.id)?;
            permission::answer(daemon, &host, &approval, ask, &run, &p).await
        }
        Ask::Budget(ask) => {
            let run = waiting(run, p.id)?;
            let yes = yes_no(&p, "budget", "go on", "stop the run")?;
            budget::answer(daemon, &host, &approval, ask, &run, yes).await
        }
        Ask::Trust(ask) => {
            let yes = yes_no(&p, "trust", "apply the change", "keep the version in force")?;
            trust::answer(daemon, &host, &approval, ask, yes).await
        }
        Ask::Mention(_) => {
            let yes = yes_no(&p, "mention", "seen", "dismiss it")?;
            mention::answer(daemon, &host, &approval, yes).await
        }
        Ask::RunStart(ask) => {
            let yes = yes_no(&p, "run start", "start the bot", "start nothing")?;
            request::answer(daemon, &host, &approval, ask, yes).await
        }
        Ask::Proposal(ask) => proposal::answer(daemon, &host, &approval, ask, &p).await,
        Ask::SkillChange(ask) => skill::answer(daemon, &host, &approval, ask, &p).await,
        Ask::McpTools(ask) => {
            let yes = yes_no(&p, "MCP tools", "offer them to bots", "leave them out")?;
            mcp_tools::answer(daemon, &host, &approval, ask, yes).await
        }
    }
}

/// The run that asked, if it still waits for the answer.
fn waiting(run: Option<runs::Run>, id: u64) -> Result<runs::Run, Failure> {
    run.filter(|r| r.status == RunStatus::Waiting)
        .ok_or_else(|| {
            Failure::new(
                code::CONFLICT,
                format!("the run that asked approval {id} isn't waiting anymore"),
            )
        })
}

/// The answer to a `kind` ask that is yes (`once`) or no (`deny`), with
/// nothing to edit.
fn yes_no(p: &ApprovalResolveParams, kind: &str, yes: &str, no: &str) -> Result<YesNo, Failure> {
    let Some(answer) = super::grant_scope(p.answer).yes_no() else {
        return Err(Failure::new(
            code::CONFLICT,
            format!("a {kind} ask is answered `once` ({yes}) or `deny` ({no})"),
        ));
    };
    if p.command.is_some() {
        return Err(Failure::new(
            code::INVALID_PARAMS,
            format!("a {kind} ask has no command to edit"),
        ));
    }
    Ok(answer)
}

/// The redactor for what a run's ask shows: with the `.env` values of the
/// project it works in (spec §16.2), like its notices.
async fn redactor_for(daemon: &Daemon, run: Option<&runs::Run>) -> Redactor {
    let root = run.and_then(|r| r.workspace_path.as_deref()).map(Path::new);
    redaction::redactor(daemon, root).await
}

async fn find(host: &FactoryHost, id: u64) -> Result<(Approval, Option<runs::Run>), Failure> {
    let n = stored(id);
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

/// Words of a bot's, a server's or a file's, as an ask shows them: without
/// secrets (spec §16.2), and with a mark for each character you wouldn't
/// see, so your OK covers nothing you weren't shown.
fn shown(text: &str, secrets: &Redactor) -> String {
    marked(&secrets.redact(text)).into_owned()
}

/// An approval as clients see it.
fn info(a: &Approval, run: Option<&runs::Run>, secrets: &Redactor) -> ApprovalInfo {
    ApprovalInfo {
        id: wire(a.id),
        status: super::approval_status(a.status),
        run: run.and_then(|r| u64::try_from(r.number).ok()),
        requested_by: a.requested_by.clone(),
        channel: a.channel.clone(),
        ask: ask_info(&a.ask, secrets),
        answer: a
            .resolution
            .as_ref()
            .map(|r| super::grant_scope_info(r.answer)),
        created_at_ms: a.created_at_ms,
    }
}

fn ask_info(ask: &Ask, secrets: &Redactor) -> forge_proto::Ask {
    use forge_proto::Ask as W;
    let shown = |text: &str| shown(text, secrets);
    let all = |texts: &[String]| texts.iter().map(|t| shown(t)).collect();
    match ask {
        Ask::Permission(p) => W::Permission(permission_info(p, secrets)),
        Ask::Budget(b) => W::Budget(forge_proto::BudgetAsk {
            budget: super::budget(b.budget),
            reached: b.reached.clone(),
            more: b.more.clone(),
        }),
        Ask::Trust(t) => W::Trust(forge_proto::TrustAsk {
            path: shown(&t.path),
            change: super::trust_change(t.change),
            sha256: t.sha256.to_string(),
        }),
        Ask::Proposal(p) => W::Proposal(forge_proto::ProposalAsk {
            bot: p.bot.clone(),
            file: p.file.clone(),
            rules: all(&p.rules),
            from_approval: wire(p.from_approval),
        }),
        // Its diff is [`skill::describe`]'s: it needs the file as it is.
        Ask::SkillChange(s) => W::SkillChange(forge_proto::SkillChangeAsk {
            bot: s.bot.clone(),
            skill: s.skill.clone(),
            file: s.file(),
            reason: shown(&s.reason),
            tainted: s.tainted,
            diff: Vec::new(),
            more: 0,
            stale: false,
        }),
        // The server's own words: what it says its tools do.
        Ask::McpTools(m) => W::McpTools(forge_proto::McpToolsAsk {
            server: m.server.clone(),
            reach: shown(&m.reach),
            settings: all(&m.settings),
            known: m.known,
            tools: m
                .tools
                .iter()
                .map(|t| forge_proto::McpToolAsked {
                    name: shown(&t.name),
                    description: shown(&t.description),
                    arguments: all(&t.arguments),
                    schema: shown(&t.schema),
                    changed: t.changed,
                })
                .collect(),
        }),
        Ask::Mention(m) => W::Mention(forge_proto::MentionAsk {
            bot: m.bot.clone(),
            channel: m.channel.clone(),
            run: m.run,
            text: shown(&m.text),
            tainted: m.tainted,
        }),
        Ask::RunStart(r) => W::RunStart(forge_proto::RunStartAsk {
            bot: r.bot.clone(),
            by: r.by.clone(),
            channel: r.channel.clone(),
            run: r.run,
            text: shown(&r.text),
            trust: super::trust_label(r.trust),
            // Said by [`request::describe`], which knows the factory.
            model: None,
            project: None,
            tainted: r.tainted,
        }),
    }
}

/// A permission ask, with all a bot wrote as [`shown`].
fn permission_info(p: &PermissionAsk, secrets: &Redactor) -> forge_proto::PermissionAsk {
    let shown = |text: &str| shown(text, secrets);
    let target = match &p.target {
        AskTarget::Command {
            line,
            asking,
            cwd,
            given,
        } => forge_proto::AskTarget::Command {
            line: shown(line),
            asking: asking.iter().map(|a| shown(a)).collect(),
            cwd: shown(cwd),
            given: given.clone(),
        },
        AskTarget::File { op, path } => forge_proto::AskTarget::File {
            op: super::file_op(*op),
            path: shown(path),
        },
        AskTarget::Card { project, title } => forge_proto::AskTarget::Card {
            project: project.clone(),
            title: shown(title),
        },
        AskTarget::Comment { card, text } => forge_proto::AskTarget::Comment {
            card: wire(*card),
            text: shown(text),
        },
        AskTarget::Tool {
            server,
            tool,
            arguments,
        } => forge_proto::AskTarget::Tool {
            server: server.clone(),
            tool: shown(tool),
            arguments: shown(arguments),
        },
    };
    let keep = match &p.keep {
        Keep::Rules(rules) => forge_proto::Keep::Rules(rules.iter().map(|r| shown(r)).collect()),
        Keep::OnlyOnce(why) => forge_proto::Keep::OnlyOnce(shown(why)),
    };
    forge_proto::PermissionAsk {
        tool: p.tool.clone(),
        target,
        reason: p.reason.as_deref().map(shown),
        keep,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_proto::GrantScope;
    use std::time::Duration;

    #[tokio::test]
    async fn nothing_is_answered_while_forged_shuts_down() {
        let home = tempfile::tempdir().expect("a home");
        let cfg = crate::daemon::DaemonConfig::in_dir(home.path().to_path_buf());
        let daemon = Daemon::start(cfg).await.expect("forged starts");
        daemon.drain(Duration::ZERO).await;
        let refused = resolve(
            &daemon,
            ApprovalResolveParams {
                factory: None,
                id: 1,
                answer: GrantScope::Once,
                command: None,
            },
        )
        .await
        .expect_err("refused while draining")
        .into_rpc();
        assert_eq!(refused.code, code::SHUTTING_DOWN);
    }
}
