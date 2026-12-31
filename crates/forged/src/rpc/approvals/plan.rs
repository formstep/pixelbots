//! Answering a project a bot proposes, or a change to one (spec §8.4, ADR
//! 50): `once` makes all of it in one transaction, and `deny` nothing.
//!
//! What a yes would do is worked out again first ([`plans`]). If it isn't
//! what you were shown, nothing is made, the ask stays, and it says why:
//! your yes is only to what stood in it.

use super::super::{Failure, folders};
use super::bot::{self, Written};
use super::{as_shown, info, name_shown, redactor_for};
use crate::board;
use crate::daemon::Daemon;
use crate::host::FactoryHost;
use crate::plans::{self, WorkedOut};
use forge_core::Slug;
use forge_core::approval::plan::Then;
use forge_core::approval::{PlanAsk, ProjectChangeAsk, Resolution, YesNo};
use forge_core::board::{Priority, Who};
use forge_core::diff::Change;
use forge_core::redact::Redactor;
use forge_core::text::Lines;
use forge_proto::{ApprovalInfo, PlanCard, PlanSetsOff, PlanThen};
use forge_store::approvals::{self, Approval};
use forge_store::cards::{self, NewCard};
use forge_store::projects;
use forge_store::runs::Run;
use forge_store::{StoreError, Tx};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Your answer to a plan for a project.
pub(super) async fn answer(
    daemon: &Arc<Daemon>,
    host: &Arc<FactoryHost>,
    (approval, run): (&Approval, Option<&Run>),
    ask: &PlanAsk,
    yes: YesNo,
) -> Result<ApprovalInfo, Failure> {
    if yes == YesNo::No {
        return no(daemon, host, approval, run).await;
    }
    // Nothing of a project or a folder changes from here to the write.
    let _one_at_a_time = host.places.lock().await;
    // Nor does a factory file, if it writes some.
    let _one_change = match ask.new_bots.as_slice() {
        [] => None,
        _ => Some(host.factory_file.lock().await),
    };
    still_open(host, approval.id).await?;
    if !ask.new_bots.is_empty() {
        bot::as_it_is(daemon, host).await?;
    }
    let now = plans::work_out(daemon, host, ask.proposed()).await;
    let WorkedOut {
        plan,
        project,
        starter,
        loaded,
    } = now.map_err(|why| not_made(&why))?;
    if let Some(why) = plans::changed(ask, &plan) {
        return Err(not_made(&why));
    }
    let begins = project.folder.as_ref();
    let begins = begins.and_then(|folder| folders::begins(host, folder, None));
    let written = match ask.new_bots.as_slice() {
        [] => None,
        new => Some(Written::new(host, new).await?),
    };
    let trusted = written
        .as_ref()
        .map(|written| written.trusted(daemon, approval, loaded));
    let (id, plan) = (approval.id, ask.clone());
    let made = host.write_projects(daemon.now_ms(), move |tx| {
        let answered = approvals::answer(tx, id, &Resolution::yes_no(YesNo::Yes), "you")?;
        if let Some(trusted) = trusted {
            trusted(tx)?;
        }
        if let Some(begins) = &begins {
            begins.forget(tx)?;
        }
        projects::make(tx, &project)?;
        let mut runs = Vec::new();
        for card in make_cards(tx, &plan, &answered)? {
            runs.extend(starter.after(tx, None, &card)?);
        }
        Ok((answered, runs))
    });
    let (answered, begun) = match made.await {
        Ok(made) => made,
        Err(e) => {
            if let Some(written) = written {
                written.take_back().await;
            }
            return Err(e.into());
        }
    };
    // Before a run begins: its bot is looked up in the factory.
    if let Some(written) = written {
        written.in_force(daemon).await;
    }
    board::drive(daemon, host, begun);
    let secrets = redactor_for(daemon, run).await;
    // No run waits on it: the answer names none, so nothing follows one.
    Ok(info(&answered, None, &secrets))
}

/// Make the cards of `plan`, each after those it waits for, by your yes to
/// it.
fn make_cards(
    tx: &mut Tx<'_>,
    plan: &PlanAsk,
    yes: &Approval,
) -> Result<Vec<cards::Card>, StoreError> {
    // The board's number of each card of the plan.
    let mut numbers: BTreeMap<usize, i64> = BTreeMap::new();
    let mut made = Vec::with_capacity(plan.cards.len());
    for number in plan.in_order() {
        let card = &plan.cards[number - 1];
        let after = card.after.iter().filter_map(|n| numbers.get(n).copied());
        let blocked_by: Vec<i64> = after.collect();
        let assignee = Who::Bot(card.bot.clone());
        let new = NewCard {
            project: plan.project.as_str(),
            column: card.then.column(),
            column_id: None,
            title: &card.title,
            description: &card.text,
            priority: Priority::Normal,
            labels: &[],
            assignee: Some(&assignee),
            due: None,
            blocked_by: &blocked_by,
            run: yes.run_id.as_deref(),
        };
        let card = cards::create_planned(tx, &new, yes)?;
        numbers.insert(number, card.number);
        made.push(card);
    }
    if made.len() != plan.cards.len() {
        return Err(StoreError::Conflict(
            "the plan's cards wait for each other in a circle; nothing was made".into(),
        ));
    }
    Ok(made)
}

/// Your answer to a change to a project: only its bots and what they are
/// told.
pub(super) async fn answer_change(
    daemon: &Arc<Daemon>,
    host: &Arc<FactoryHost>,
    (approval, run): (&Approval, Option<&Run>),
    ask: &ProjectChangeAsk,
    yes: YesNo,
) -> Result<ApprovalInfo, Failure> {
    if yes == YesNo::No {
        return no(daemon, host, approval, run).await;
    }
    let _one_at_a_time = host.places.lock().await;
    still_open(host, approval.id).await?;
    if let Some(why) = plans::change_refused(host, ask) {
        return Err(Failure::conflict(format!("{why}; nothing was changed")));
    }
    let change = projects::Change {
        about: ask.instructions.as_ref().map(|told| told.now.clone()),
        bots: ask.bots.as_ref().map(|bots| bots.now.clone()),
        ..projects::Change::default()
    };
    let (id, project) = (approval.id, ask.project.clone());
    let changed = host.write_projects(daemon.now_ms(), move |tx| {
        let answered = approvals::answer(tx, id, &Resolution::yes_no(YesNo::Yes), "you")?;
        projects::change(tx, &project, &change)?;
        Ok(answered)
    });
    let answered = changed.await?;
    let secrets = redactor_for(daemon, run).await;
    Ok(info(&answered, None, &secrets))
}

/// Your no to an ask that makes nothing then.
pub(super) async fn no(
    daemon: &Daemon,
    host: &FactoryHost,
    approval: &Approval,
    run: Option<&Run>,
) -> Result<ApprovalInfo, Failure> {
    let id = approval.id;
    let answered = host.write(daemon.now_ms(), move |tx| {
        approvals::answer(tx, id, &Resolution::yes_no(YesNo::No), "you")
    });
    let answered = answered.await?;
    let secrets = redactor_for(daemon, run).await;
    Ok(info(&answered, None, &secrets))
}

/// Refused if another answer came while this one waited for the projects: it
/// says so, and not that what that one made is in the way.
pub(super) async fn still_open(host: &FactoryHost, id: i64) -> Result<(), StoreError> {
    let open = host.store.read(move |c| approvals::still_open(c, id));
    open.await.map(drop)
}

fn not_made(why: &str) -> Failure {
    Failure::conflict(format!("{why}; nothing was made"))
}

fn names(bots: &[Slug], secrets: &Redactor) -> Vec<String> {
    let each = bots.iter();
    each.map(|bot| name_shown(bot.as_str(), secrets)).collect()
}

/// The ask, as clients see it: whether it can still be made is
/// [`describe`]'s.
pub(super) fn shown(ask: &PlanAsk, secrets: &Redactor) -> forge_proto::PlanAsk {
    let named = |name: &str| name_shown(name, secrets);
    let numbers = |cards: &[usize]| -> Vec<u64> {
        let each = cards.iter();
        each.map(|n| u64::try_from(*n).unwrap_or(u64::MAX))
            .collect()
    };
    let cards = ask.cards.iter().map(|card| PlanCard {
        title: as_shown(&card.title, Lines::One, secrets),
        text: as_shown(&card.text, Lines::Many, secrets),
        bot: named(card.bot.as_str()),
        after: numbers(&card.after),
        then: match card.then {
            Then::Starts => PlanThen::Starts,
            Then::Waits => PlanThen::Waits,
            Then::Backlog => PlanThen::Backlog,
        },
        work: as_shown(&card.work, Lines::One, secrets),
    });
    let sets_off = ask.sets_off.iter().map(|set| PlanSetsOff {
        routine: named(set.routine.as_str()),
        starts: as_shown(&set.starts, Lines::One, secrets),
        cards: numbers(&set.cards),
    });
    let folder = ask.folder.as_ref();
    forge_proto::PlanAsk {
        by: named(&ask.by),
        project: named(ask.project.as_str()),
        instructions: as_shown(&ask.instructions, Lines::Many, secrets),
        new_bots: ask
            .new_bots
            .iter()
            .map(|b| bot::new_bot(b, secrets))
            .collect(),
        bots: names(&ask.bots, secrets),
        folder: folder.map(|folder| named(folder.name.as_str())),
        path: folder.map(|folder| named(&folder.path.display().to_string())),
        cards: cards.collect(),
        sets_off: sets_off.collect(),
        tainted: ask.tainted,
        stale: None,
    }
}

/// The change, as clients see it, as [`shown`] says a plan.
pub(super) fn change_shown(
    ask: &ProjectChangeAsk,
    secrets: &Redactor,
) -> forge_proto::ProjectChangeAsk {
    let told = ask.instructions.as_ref();
    let bots = ask.bots.as_ref();
    forge_proto::ProjectChangeAsk {
        by: name_shown(&ask.by, secrets),
        project: name_shown(ask.project.as_str(), secrets),
        instructions: told
            .map(|told| super::diff_lines(&Change::between(&told.was, &told.now, secrets))),
        bots: bots.map(|bots| forge_proto::Was {
            was: names(&bots.was, secrets),
            now: names(&bots.now, secrets),
        }),
        tainted: ask.tainted,
        stale: None,
    }
}

/// Say of an ask that waits why it can't be made any more as it's shown, if
/// it can't.
pub(super) async fn describe(
    daemon: &Daemon,
    host: &FactoryHost,
    shown: &mut ApprovalInfo,
    secrets: &Redactor,
    ask: Waiting<'_>,
) {
    let why = match ask {
        Waiting::Plan(ask) => match plans::work_out(daemon, host, ask.proposed()).await {
            Ok(now) => plans::changed(ask, &now.plan),
            Err(why) => Some(why),
        },
        Waiting::Change(ask) => plans::change_refused(host, ask),
    };
    let why = why.map(|why| as_shown(&why, Lines::One, secrets));
    match &mut shown.ask {
        forge_proto::Ask::Plan(plan) => plan.stale = why,
        forge_proto::Ask::ProjectChange(change) => change.stale = why,
        _ => {}
    }
}

/// An ask about a project that waits for you.
#[derive(Clone, Copy)]
pub(super) enum Waiting<'a> {
    Plan(&'a PlanAsk),
    Change(&'a ProjectChangeAsk),
}
