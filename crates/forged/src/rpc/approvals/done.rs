//! Answering whether a card is done (spec §8.4, §10.1): `once` puts it in
//! Done, and `deny` with your words has its bot work on with them. What it
//! asks must be so still; if not, nothing is done and you're asked anew,
//! which the refusal says.

use super::super::{Failure, chat};
use super::cards::{sets_off, start};
use super::{as_shown, info, name_shown, redactor_for};
use crate::board::{self, Starter, done, own_bot};
use crate::daemon::Daemon;
use crate::host::FactoryHost;
use crate::redaction;
use crate::rpc::wire;
use forge_core::Slug;
use forge_core::approval::{DoneAsk, DoneChanged, LastSaid};
use forge_core::redact::Redactor;
use forge_core::text::Lines;
use forge_proto::{ApprovalInfo, ApprovalResolveParams, GrantScope};
use forge_store::approvals::Approval;
use forge_store::runs::Run;
use forge_store::{StoreError, Tx, cards};
use std::sync::Arc;

/// Your answer, before it's looked at whether the ask still fits.
enum Answer {
    Done,
    NotDone(chat::Said, Slug),
}

pub(super) async fn answer(
    daemon: &Arc<Daemon>,
    host: &Arc<FactoryHost>,
    (approval, run): (&Approval, Option<&Run>),
    ask: &DoneAsk,
    p: &ApprovalResolveParams,
) -> Result<ApprovalInfo, Failure> {
    let secrets = redaction::for_factory(daemon, host).await;
    let starter = Arc::new(Starter::new(daemon, host, secrets).map_err(Failure::conflict)?);
    let answer = read(daemon, host, &starter, ask, p)?;
    let (open, asked) = (approval.clone(), ask.clone());
    let (taken, begun) = host
        .write(daemon.now_ms(), move |tx| {
            // Kept even though your answer isn't taken, so it's no error yet.
            if let Some(anew) = starter.asked_anew(tx, &open, &asked)? {
                return Ok((Err(anew), Vec::new()));
            }
            let (taken, begun) = match &answer {
                Answer::Done => {
                    let taken = done::yes(tx, &open)?;
                    (taken, starter.put_in_done(tx, asked.card)?)
                }
                Answer::NotDone(said, bot) => {
                    let taken = done::no(tx, &open)?;
                    (taken, works_on(tx, &starter, asked.card, bot, said)?)
                }
            };
            Ok((Ok(taken), begun))
        })
        .await?;
    match taken {
        Ok(answered) => {
            board::drive(daemon, host, begun);
            let secrets = redactor_for(daemon, run).await;
            Ok(info(&answered, run, &secrets))
        }
        Err(anew) => Err(changed(&anew, ask.card)),
    }
}

/// Your answer in `p`, if it's one that `ask` takes.
fn read(
    daemon: &Daemon,
    host: &FactoryHost,
    starter: &Arc<Starter>,
    ask: &DoneAsk,
    p: &ApprovalResolveParams,
) -> Result<Answer, Failure> {
    if p.command.is_some() {
        return Err(Failure::invalid("this ask has no command to edit"));
    }
    let how = || {
        format!(
            "say what's missing, and its bot works on: forge card not-done {} \"…\"",
            ask.card
        )
    };
    match (p.answer, p.words.as_deref()) {
        (GrantScope::Once, None) => Ok(Answer::Done),
        (GrantScope::Once, Some(_)) => Err(Failure::invalid(format!(
            "a yes takes no words; if it isn't done, {}",
            how()
        ))),
        (GrantScope::Deny, Some(words)) if !words.trim().is_empty() => {
            let Some(bot) = &ask.after.works_on else {
                return Err(Failure::conflict(format!(
                    "no bot would work on: card #{} has none",
                    ask.card
                )));
            };
            let words = (ask.card, bot.as_str(), words);
            let said = chat::to_work_on(daemon, host, Arc::clone(starter), words)?;
            Ok(Answer::NotDone(said, bot.clone()))
        }
        (GrantScope::Deny, _) => Err(Failure::invalid(how())),
        (GrantScope::Run | GrantScope::Mac | GrantScope::Team, _) => {
            Err(Failure::conflict(format!(
                "whether a card is done is answered `once` (it is); if it isn't, {}",
                how()
            )))
        }
    }
}

/// Write what you `said` on card `number` and have `bot` work on with it, or
/// neither.
fn works_on(
    tx: &mut Tx<'_>,
    starter: &Starter,
    number: i64,
    bot: &Slug,
    said: &chat::Said,
) -> Result<Vec<Run>, StoreError> {
    let card = cards::get(tx.conn(), number)?;
    if let Some(card) = card.filter(|card| own_bot(card, bot.as_str()).is_some())
        && let Err(held) = starter.would(tx.conn(), &card, bot)?
    {
        let (board::Held::Going(why) | board::Held::Cannot(why)) = held;
        return Err(StoreError::Conflict(format!(
            "{bot} can't work on card #{number}: {why}"
        )));
    }
    let (_, came) = said.write(tx)?;
    Ok(came.runs)
}

/// That your answer wasn't taken, and where you're asked again.
fn changed(anew: &Approval, card: i64) -> Failure {
    let what = match &anew.ask {
        forge_core::approval::Ask::Done(DoneAsk {
            changed: Some(DoneChanged::Starts),
            ..
        }) => format!("what card #{card} starts once it's done"),
        _ => format!("card #{card}"),
    };
    Failure::conflict(format!(
        "{what} has changed since, so nothing was done; you're asked again as it is now: \
         forge approval show {}",
        anew.id
    ))
}

pub(in crate::rpc) fn files_changed(
    changed: forge_core::diff::FilesChanged,
) -> forge_proto::FilesChanged {
    forge_proto::FilesChanged {
        files: changed.files,
        added: changed.added,
        removed: changed.removed,
    }
}

/// The ask, as clients see it. The card's version isn't told: it's for the
/// check that what you answer is still so.
pub(super) fn shown(asked: &DoneAsk, secrets: &Redactor) -> forge_proto::DoneAsk {
    let one = |text: &str| as_shown(text, Lines::One, secrets);
    let named = |name: &str| name_shown(name, secrets);
    let said = |said: &LastSaid| forge_proto::LastSaid {
        bot: named(&said.bot),
        message: said.message.clone(),
        at_ms: said.at_ms,
        text: as_shown(&said.text, Lines::Many, secrets),
    };
    let edited = asked.edited.iter().map(|file| forge_proto::EditedFile {
        path: named(&file.path),
        lines: file.lines.map(|lines| forge_proto::LineCount {
            added: lines.added,
            removed: lines.removed,
        }),
        deleted: file.deleted,
    });
    let after = &asked.after;
    let stays = after.stays.iter().map(|stays| forge_proto::StaysAsk {
        card: wire(stays.card),
        why: one(&stays.why),
    });
    forge_proto::DoneAsk {
        card: wire(asked.card),
        title: one(&asked.title),
        workflow: asked.workflow.as_deref().map(named),
        said: asked.said.as_ref().map(said),
        tainted: asked.tainted,
        edited: edited.collect(),
        branch: asked.branch.as_ref().map(|branch| forge_proto::DoneBranch {
            name: named(&branch.name),
            onto: named(&branch.onto),
            changed: branch.changed.map(files_changed),
        }),
        starts: after.starts.iter().map(|s| start(s, secrets)).collect(),
        stays: stays.collect(),
        sets_off: after
            .sets_off
            .iter()
            .map(|s| sets_off(s, secrets))
            .collect(),
        works_on: after.works_on.as_ref().map(|bot| named(bot.as_str())),
        changed: asked.changed.map(|changed| match changed {
            DoneChanged::Card => forge_proto::DoneChanged::Card,
            DoneChanged::Starts => forge_proto::DoneChanged::Starts,
        }),
    }
}
