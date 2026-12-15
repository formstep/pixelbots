//! Answering a permission ask (spec §8.4): once, for this run, always on
//! this Mac, for the team, or deny. An answer is checked against the rules
//! in force now before it's stored; the grants it gives are stored with it,
//! and the Mac's once the answer is taken.

use super::super::Failure;
use super::{info, redactor_for};
use crate::asks;
use crate::daemon::Daemon;
use crate::host::{FactoryHost, post_notice_as};
use crate::permits;
use crate::tools::command::{self, Check};
use forge_core::Slug;
use forge_core::approval::{Ask, GrantScope, PermissionAsk, ProposalAsk, Resolution};
use forge_core::command::parse;
use forge_core::permissions::{Grant, Mode};
use forge_core::redact::Redactor;
use forge_proto::{ApprovalInfo, ApprovalResolveParams, code};
use forge_store::approvals::{self, Approval, NewApproval};
use forge_store::{run_grants, runs};
use std::sync::Arc;

pub(super) async fn answer(
    daemon: &Arc<Daemon>,
    host: &Arc<FactoryHost>,
    approval: &Approval,
    ask: &PermissionAsk,
    run: &runs::Run,
    p: &ApprovalResolveParams,
) -> Result<ApprovalInfo, Failure> {
    let bot = Slug::new(&run.bot)
        .map_err(|e| Failure::new(code::INTERNAL, format!("the run's bot: {e}")))?;
    let secrets = redactor_for(daemon, Some(run)).await;
    let resolution = check_answer(host, run, ask, p, &secrets).await?;
    let grants = grants(ask, &resolution)?;

    let run_grants = match resolution.answer {
        GrantScope::Run | GrantScope::Team => grants.clone(),
        GrantScope::Once | GrantScope::Mac | GrantScope::Deny => Vec::new(),
    };
    let proposal = (resolution.answer == GrantScope::Team).then(|| {
        Ask::Proposal(ProposalAsk {
            bot: run.bot.clone(),
            file: format!("bots/{}/bot.toml", run.bot),
            rules: resolution.rules.clone(),
            from_approval: approval.id,
        })
    });
    // It quotes the bot's command: shown without secrets, with bot trust.
    let notice = secrets
        .redact(&asks::answered(&run.bot, ask, &resolution))
        .into_owned();
    let answer = Answer {
        resolution: resolution.clone(),
        run_grants,
        proposal,
        notice,
    };
    let (answered, waiting) = store(daemon, host, approval, run, answer).await?;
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
    crate::runs::spawn(Arc::clone(daemon), Arc::clone(host), waiting.clone());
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
    resolution: Resolution,
    /// Grants for the run, as JSON.
    run_grants: Vec<Grant>,
    /// A proposal to the team.
    proposal: Option<Ask>,
    /// What the run's channel is told.
    notice: String,
}

/// Store an answer, its run grants and its proposal, and say so in the
/// run's channel, in one transaction, if the run still waits.
async fn store(
    daemon: &Daemon,
    host: &FactoryHost,
    approval: &Approval,
    run: &runs::Run,
    answer: Answer,
) -> Result<(Approval, runs::Run), Failure> {
    let Answer {
        resolution,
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
            let waiting = runs::waiting(tx, &run_id)?;
            let answered = approvals::answer(tx, id, &resolution, "you")?;
            for g in &run_grants {
                run_grants::add(tx, &run_id, &subject, g)?;
            }
            if let Some(ask) = &proposal {
                approvals::ask(
                    tx,
                    NewApproval {
                        ask,
                        run_id: Some(&run_id),
                        call_key: None,
                        requested_by: &requested_by,
                        channel: Some(&channel),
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
    let answer = super::super::grant_scope(p.answer);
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
    // A denial runs nothing, so it needs no rules: it is taken even while
    // the factory can't be loaded.
    if answer == GrantScope::Deny {
        return Ok(Resolution {
            answer,
            command: edited.map(String::from),
            rules: Vec::new(),
        });
    }
    // What an `always` answer keeps, checked against the rules in force
    // now: a factory policy that asks each time, or a command no rule can
    // say, leaves only once or deny.
    let loaded = host
        .loaded()
        .map_err(|e| Failure::new(code::CONFLICT, format!("the factory can't be used: {e}")))?;
    let in_force = permits::for_run(host, &loaded.factory, run).await?;
    let asking = match &line {
        None => Vec::new(),
        Some(line) => match command::check(line, &in_force) {
            (Check::Deny(_), decision) => {
                let why = format!("{}; it can't be allowed.", command::refusal(&decision));
                return Err(Failure::new(code::CONFLICT, secrets.redact(&why)));
            }
            (Check::Ask(asking), _) => asking,
            (Check::Allow, _) => Vec::new(),
        },
    };
    // A rule you keep is one you were shown: the card shows the rules of
    // the command as asked, so an edited command is allowed only once.
    if answer.keeps() && edited.is_some() {
        return Err(Failure::new(
            code::CONFLICT,
            "an edited command can be allowed once or denied; to keep a rule, \
             answer the command as it was asked",
        ));
    }
    let rules = if answer.keeps() {
        asks::keepable(line.as_ref(), ask.file_op, &asking, &in_force, secrets).map_err(|why| {
            Failure::new(code::CONFLICT, format!("{why}; allow it once or deny it"))
        })?
    } else {
        Vec::new()
    };
    if answer.keeps() && rules.is_empty() {
        return Err(Failure::new(
            code::CONFLICT,
            "nothing in it needs a rule now; allow it once or deny it",
        ));
    }
    Ok(Resolution {
        answer,
        command: edited.map(String::from),
        rules,
    })
}

/// The grants an answer gives: always-rules for run, Mac and team answers.
fn grants(ask: &PermissionAsk, resolution: &Resolution) -> Result<Vec<Grant>, Failure> {
    if !resolution.answer.keeps() {
        return Ok(Vec::new());
    }
    if ask.command.is_none() {
        let op = ask
            .file_op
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
