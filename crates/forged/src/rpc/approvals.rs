//! `approval.*`: what waits on you, and your answers (spec §8.4).
//!
//! Every answer goes through [`resolve`]: the ask must still be pending,
//! then its kind decides who takes the answer. A permission answer is
//! checked before it's stored (an edited command must parse and must not
//! contain anything the bot may never run; an `always` answer needs rules
//! that say what it allows); a budget, trust, mention or run-start ask is
//! answered yes or no, and so is a proposal, whose text you may edit first
//! if it's a skill change or a brief (`proposal.edit`, [`proposed`]).
//! The run then goes on by itself, checking the call again before running
//! it.
//!
//! What an ask looks like is [`shown`]'s, and what a phone gets of it and
//! sends is [`to_phone`]'s.

mod bot;
mod brief;
mod budget;
mod cards;
mod decision;
mod done;
mod gate;
mod mcp_tools;
mod mention;
mod permission;
mod plan;
mod proposal;
pub(super) mod proposed;
pub(super) mod question;
mod read_code;
mod request;
mod shown;
mod skill;
mod term;
pub(super) mod to_phone;
mod trust;

pub(super) use done::files_changed;
pub(super) use shown::as_shown;
use shown::{as_sent, asked_write, described, diff_lines, info, name_shown};

use super::{Failure, admitting, host};
use crate::daemon::Daemon;
use crate::host::FactoryHost;
use crate::phone::answers::{self, Answerer, Claim};
use crate::redaction;
use crate::rpc::stored;
use forge_core::approval::{ApprovalStatus, Ask, Via, YesNo};
use forge_core::caller::Caller;
use forge_core::redact::Redactor;
use forge_core::run::RunStatus;
use forge_proto::{ApprovalInfo, ApprovalListParams, ApprovalParams, ApprovalResolveParams, code};
use forge_store::approvals::{self, Approval};
use forge_store::runs;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

pub async fn list(daemon: &Daemon, p: ApprovalListParams) -> Result<Vec<ApprovalInfo>, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    listed(daemon, &host, &p).await
}

async fn listed(
    daemon: &Daemon,
    host: &FactoryHost,
    p: &ApprovalListParams,
) -> Result<Vec<ApprovalInfo>, Failure> {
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
        shown.push(described((daemon, host), a, run.as_ref(), &redactors[&root]).await);
    }
    Ok(shown)
}

pub async fn get(daemon: &Daemon, p: ApprovalParams) -> Result<ApprovalInfo, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let (a, run) = find(&host, p.id).await?;
    Ok(as_sent((daemon, &host), &a, run.as_ref()).await)
}

/// Answer an ask, as you said on `by`. The run that waits for it goes on by
/// itself.
pub async fn resolve(
    daemon: &Arc<Daemon>,
    p: ApprovalResolveParams,
    by: Answerer,
) -> Result<ApprovalInfo, Failure> {
    admitting(daemon)?;
    let host = host(daemon, p.factory.as_deref())?;
    let (approval, run) = find(&host, p.id).await?;
    let via = may_answer((daemon, &host), (&approval, run.as_ref()), &p, by).await?;
    // Nobody would read them on another: you'd think its bot had. A question
    // is refused below, with the command that does take words.
    let reads_words = matches!(
        approval.ask,
        Ask::Permission(_) | Ask::Done(_) | Ask::Question(_)
    );
    if p.words.is_some() && !reads_words {
        return Err(Failure::invalid(
            "only an ask for permission, or whether a card is done, takes words",
        ));
    }
    match &approval.ask {
        Ask::Permission(ask) => {
            let run = waiting(run, p.id)?;
            permission::answer(daemon, &host, &approval, ask, &run, (&p, via)).await
        }
        Ask::Budget(ask) => {
            let run = waiting(run, p.id)?;
            let yes = yes_no(&p, "budget", "go on", "stop the run")?;
            budget::answer(daemon, &host, &approval, ask, &run, (yes, via)).await
        }
        Ask::Trust(ask) => {
            let yes = yes_no(&p, "trust", "apply the change", "keep the version in force")?;
            trust::answer(daemon, &host, &approval, ask, yes).await
        }
        Ask::Mention(_) => {
            let yes = yes_no(&p, "mention", "seen", "dismiss it")?;
            mention::answer(daemon, &host, &approval, (yes, via)).await
        }
        Ask::RunStart(ask) => {
            let yes = yes_no(&p, "run start", "start the bot", "start nothing")?;
            request::answer(daemon, &host, &approval, ask, (yes, via)).await
        }
        Ask::Proposal(ask) => proposal::answer(daemon, &host, &approval, ask, &p).await,
        Ask::SkillChange(ask) => {
            let file = proposed::File::skill(ask)?;
            proposed::answer(daemon, &host, &approval, file, &p).await
        }
        Ask::Brief(ask) => {
            let file = proposed::File::brief(ask)?;
            proposed::answer(daemon, &host, &approval, file, &p).await
        }
        Ask::Term(ask) => {
            let file = proposed::File::term(ask);
            proposed::answer(daemon, &host, &approval, file, &p).await
        }
        Ask::Decision(ask) => {
            let file = proposed::File::decision(ask)?;
            proposed::answer(daemon, &host, &approval, file, &p).await
        }
        Ask::McpTools(ask) => {
            let (yes, no) = if ask.server_only() {
                ("start it", "leave it off")
            } else {
                ("offer them to bots", "leave them out")
            };
            let yes = yes_no(&p, "MCP tools", yes, no)?;
            mcp_tools::answer(daemon, &host, &approval, ask, yes).await
        }
        Ask::Gate(ask) => {
            let yes = yes_no(&p, "gate", "pass it", "stop it there")?;
            gate::answer(daemon, &host, &approval, ask, (yes, via)).await
        }
        Ask::Done(ask) => {
            done::answer(daemon, &host, (&approval, run.as_ref()), ask, &p, via).await
        }
        Ask::Question(_) => Err(question::isnt_resolved(p.id)),
        Ask::Plan(ask) => {
            let yes = yes_no(&p, "plan", "make it", "make nothing")?;
            plan::answer(daemon, &host, (&approval, run.as_ref()), ask, yes).await
        }
        Ask::ProjectChange(ask) => {
            let yes = yes_no(&p, "project change", "change it", "leave it as it is")?;
            plan::answer_change(daemon, &host, (&approval, run.as_ref()), ask, yes).await
        }
        Ask::NewBot(ask) => {
            let yes = yes_no(&p, "new bot", "make it", "make nothing")?;
            bot::answer(daemon, &host, (&approval, run.as_ref()), ask, yes).await
        }
        Ask::BotChange(ask) => {
            let yes = yes_no(&p, "bot change", "change it", "leave it as it is")?;
            bot::answer_change(daemon, &host, (&approval, run.as_ref()), ask, yes).await
        }
        Ask::ReadCode(ask) => {
            let yes = yes_no(&p, "reading", "the lead may read your code", "not now")?;
            read_code::answer(daemon, &host, &approval, ask, yes).await
        }
    }
}

/// Whether the ask still waits and `by` may give it the answer `p`: the
/// phone it comes from, with what it signed. The order is the spec's
/// (docs/spec-relay.md §6.2).
async fn may_answer(
    (daemon, host): (&Daemon, &FactoryHost),
    (approval, run): (&Approval, Option<&runs::Run>),
    p: &ApprovalResolveParams,
    by: Answerer,
) -> Result<Option<Via>, Failure> {
    let claim = match by {
        Answerer::Mac => None,
        Answerer::Phone { number, signed } => {
            let kind = approval.ask.kind();
            Some(answers::check(&daemon.phones, kind, p, (number, signed)).await?)
        }
    };
    if approval.status != ApprovalStatus::Pending {
        return Err(Failure::new(
            code::CONFLICT,
            format!("approval {} is already {}", p.id, approval.status),
        ));
    }
    Ok(match claim {
        None => None,
        Some(Claim::Unsigned { number }) => Via::of(Caller::Phone(number)),
        Some(Claim::Signed(signed)) => {
            let asked = as_sent((daemon, host), approval, run).await;
            Some(signed.holds(&host.id, &asked)?)
        }
    })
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

/// The most that an answer in your own words is, in characters.
const MAX_WORDS: usize = 4_000;

/// Your `words` to a bot, as they're kept with your answer: without secrets.
fn kept_words(words: &str, secrets: &Redactor) -> Result<String, Failure> {
    if words.chars().count() > MAX_WORDS {
        return Err(Failure::invalid(format!(
            "the words are too long; at most {MAX_WORDS} characters"
        )));
    }
    Ok(secrets.redact(words).into_owned())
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

#[cfg(test)]
mod tests {
    use super::*;
    use forge_proto::GrantScope;
    use std::time::Duration;

    #[tokio::test]
    async fn nothing_is_answered_while_forged_shuts_down() {
        let (_home, daemon) = crate::testing::forged().await;
        daemon.drain(Duration::ZERO).await;
        let refused = resolve(
            &daemon,
            ApprovalResolveParams {
                factory: None,
                id: 1,
                answer: GrantScope::Once,
                command: None,
                words: None,
            },
            Answerer::Mac,
        )
        .await
        .expect_err("refused while draining")
        .into_rpc();
        assert_eq!(refused.code, code::SHUTTING_DOWN);
    }
}
