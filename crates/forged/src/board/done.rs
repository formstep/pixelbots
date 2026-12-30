//! `#80 is finished: done?` (spec §8.4, §10.1, ADR 46). Forge knows that a
//! card's work ended by itself, not that it's good, so it asks you, once
//! nobody works on the card any more (ADR 65): in the transaction that ends
//! its work if that's so then, else as [`keep_looking`] finds it so. What's
//! due is the store's to know ([`finished`]), so it outlives forged.
//!
//! What you're asked about is fixed: the card at its version, the commit its
//! branch is at, and all that its move to Done does
//! ([`Starter::after_done`]), read again as you answer. If any has changed,
//! nothing you answered is done and you're asked anew.
//!
//! Your yes brings in the work that's on a branch ([`crate::copies::arriving`]),
//! and the card is in Done after that; any other is in Done at once
//! ([`Starter::yes`]).

use super::Starter;
use crate::copies::left;
use crate::daemon::Daemon;
use crate::host::FactoryHost;
use crate::redaction;
use forge_core::approval::{
    AfterDone, Agreed, DoneAsk, DoneBranch, DoneChanged, LastSaid, Resolution, SetsOff, StartAsk,
    StaysAsk, YesNo,
};
use forge_core::arrival::{Cause, Missed};
use forge_core::board::columns::{BoardColumn, Spot};
use forge_core::board::{Column, Who};
use forge_core::chat::answers_on_card;
use forge_core::config::Factory;
use forge_core::run::RunStatus;
use forge_core::workflow::Workflow;
use forge_store::approvals::{self, Approval};
use forge_store::card_arrivals::{self, Step};
use forge_store::card_copies::{self, Copy};
use forge_store::cards::{self, By, Card, finished};
use forge_store::messages::Message;
use forge_store::runs::Run;
use forge_store::{Connection, StoreError, Tx, file_changes, workflow_runs};
use std::sync::Arc;

/// An ask that your answer didn't fit any more.
#[derive(Debug, Clone, Copy)]
pub struct Stale {
    pub changed: DoneChanged,
    /// The one that took its place; `None` if you're asked once nobody works
    /// on the card.
    pub anew: Option<i64>,
}

impl Starter {
    /// Ask whether card `number` is done, if its work ended and nobody works
    /// on it any more ([`finished::to_ask_about`]).
    pub(super) fn ask_once_quiet(&self, tx: &mut Tx<'_>, number: i64) -> Result<(), StoreError> {
        let Some(card) = finished::to_ask_about(tx.conn(), number)? else {
            return Ok(());
        };
        let (asked, last) = self.whether_done(tx.conn(), &card)?;
        approvals::ask_done(tx, asked, last.as_ref()).map(drop)
    }

    /// Whether `card` is done, to be asked as it is now, and the run that
    /// asks it. It's about all that was done since you last said that it
    /// isn't. Every such ask is made here, so none knows less than another:
    /// who asks you again only adds why.
    pub(super) fn whether_done(
        &self,
        conn: &Connection,
        card: &Card,
    ) -> Result<(DoneAsk, Option<Run>), StoreError> {
        let number = card.number;
        let work = finished::work(conn, number)?;
        let report = work.report(conn)?;
        let finished::Work { workflow, runs } = work;
        let branch = self.branch(conn, number)?;
        let last = last_of(card, &runs);
        let ids: Vec<&str> = runs.iter().map(|run| run.id.as_str()).collect();
        let asked = DoneAsk {
            card: number,
            version: card.version,
            title: card.title.clone(),
            workflow,
            said: report.map(said),
            tainted: runs.iter().any(|run| run.tainted),
            edited: file_changes::edited(conn, &ids)?,
            agreed: agreed(conn, number, branch.as_ref())?,
            missed: missed(conn, number, branch.as_ref(), last)?.map(or_again),
            branch,
            after: self.after_done(conn, card)?,
            changed: None,
        };
        Ok((asked, last.cloned()))
    }

    /// The branch the work of card `number` is on, at the commit it's at
    /// now, if it changed anything there.
    fn branch(&self, conn: &Connection, number: i64) -> Result<Option<DoneBranch>, StoreError> {
        let copy = card_copies::of_card(conn, number)?;
        let Some(copy) = copy.filter(Copy::has_work) else {
            return Ok(None);
        };
        Ok(Some(DoneBranch {
            name: copy.branch,
            onto: copy.onto,
            tip: copy.unlanded.map_or(copy.tip, |work| work.sha),
            by_pull_request: by_pull_request(conn, &self.loaded.factory, number)?,
            changed: copy.changed,
        }))
    }

    /// What `card`'s move to Done would do now, and who works on it if it
    /// isn't done.
    fn after_done(&self, conn: &Connection, card: &Card) -> Result<AfterDone, StoreError> {
        let column = self.done_column(card);
        let (mut starts, mut stays) = (Vec::new(), Vec::new());
        for (freed, bot) in cards::starting(conn, Some(card), &card.moved_to(&column))? {
            match self.starts_card(&freed, &bot) {
                Ok(what) => starts.push(StartAsk {
                    card: freed.number,
                    title: freed.title,
                    bot,
                    starts: what,
                    after: Vec::new(),
                }),
                Err(why) => stays.push(StaysAsk {
                    card: freed.number,
                    why,
                }),
            }
        }
        let no_bot = cards::waiting_with_no_bot(conn, card.number)?;
        stays.extend(no_bot.into_iter().map(|card| StaysAsk {
            card,
            why: "it has no bot".into(),
        }));
        let sets_off: Vec<SetsOff> = self.sets_off(conn, card, &column, Who::You, &starts)?;
        Ok(AfterDone {
            starts,
            stays,
            sets_off,
            works_on: self.works_on(card),
        })
    }

    /// The bot that works on with what you write on `card`: its own,
    /// wherever the card is, else the one that answers there.
    fn works_on(&self, card: &Card) -> Option<forge_core::Slug> {
        let own = card.assignee.as_ref().and_then(Who::bot);
        let own = own.filter(|bot| self.loaded.factory.bots.contains_key(bot.as_str()));
        let answers = || answers_on_card(&self.loaded.factory, card.column, card.assignee.as_ref());
        own.or_else(answers).cloned()
    }

    /// The first column of `card`'s board that acts as Done.
    fn done_column(&self, card: &Card) -> BoardColumn {
        let columns = self.columns(&card.project);
        let done = columns.first(Column::Done).cloned();
        done.unwrap_or_else(|| Column::Done.into())
    }

    /// If what the open `ask` asks isn't so any more (the card, the commit
    /// its work is at, or what its move to Done does), ask you anew, or once
    /// the card is quiet if it isn't. `None` if it's still so, and your
    /// answer to it counts.
    pub fn asked_anew(&self, tx: &mut Tx<'_>, ask: &DoneAsk) -> Result<Option<Stale>, StoreError> {
        let card = card(tx.conn(), ask.card)?;
        let (mut anew, last) = self.whether_done(tx.conn(), &card)?;
        anew.changed = ask.changed_since(anew.version, anew.branch.as_ref(), &anew.after);
        let Some(changed) = anew.changed else {
            return Ok(None);
        };
        let anew = if finished::is_quiet(tx.conn(), &card)? {
            Some(approvals::ask_done(tx, anew, last.as_ref())?.id)
        } else {
            // It's still due.
            approvals::close_done(tx, card.number)?;
            None
        };
        Ok(Some(Stale { changed, anew }))
    }

    /// Your yes to `approval`: the work of its card comes in next, if it's
    /// on a branch and no pull request brings it in; else the card is in
    /// Done. The runs to drive once the transaction is in.
    pub fn yes(
        &self,
        tx: &mut Tx<'_>,
        approval: &Approval,
        ask: &DoneAsk,
    ) -> Result<(Approval, Vec<Run>), StoreError> {
        let yes = Resolution::yes_no(YesNo::Yes);
        let taken = approvals::answer(tx, approval.id, &yes, "you")?;
        let merged_here = ask.branch.as_ref().filter(|b| !b.by_pull_request);
        let copy = card_copies::of_card(tx.conn(), ask.card)?;
        let (Some(branch), Some(copy)) = (merged_here, copy) else {
            // Forge never knows a pull request's work to be in, so the move
            // to Done doesn't answer for it: your yes does.
            finished::answered(tx, ask.card)?;
            return Ok((taken, self.put_in_done(tx, ask.card)?));
        };
        card_arrivals::agreed(tx, ask.card, &copy.repository, &branch.tip, approval.id)?;
        Ok((taken, Vec::new()))
    }

    /// Put card `number`, which you said is done, in Done, and start what
    /// that starts: the runs to drive once the transaction is in.
    pub(super) fn put_in_done(&self, tx: &mut Tx<'_>, number: i64) -> Result<Vec<Run>, StoreError> {
        let before = card(tx.conn(), number)?;
        let done = Spot::from(&self.done_column(&before));
        let after = cards::move_to(tx, number, before.version, done, By::You)?;
        self.after(tx, Some(&before), &after)
    }
}

/// Whether the work of card `number` ends as a pull request, by the last
/// workflow that ran on it, so that Forge merges nothing.
pub fn by_pull_request(
    conn: &Connection,
    factory: &Factory,
    number: i64,
) -> Result<bool, StoreError> {
    let last = workflow_runs::of_card(conn, number)?.pop();
    let workflow = last.and_then(|run| factory.workflows.get(run.workflow.as_str()));
    Ok(workflow.is_some_and(Workflow::opens_pull_request))
}

/// Your last yes to card `number`, if its `branch` has other work since and
/// that one didn't come in.
fn agreed(
    conn: &Connection,
    number: i64,
    branch: Option<&DoneBranch>,
) -> Result<Option<Agreed>, StoreError> {
    let last = card_arrivals::of_card(conn, number)?;
    let last = last.filter(|yes| !matches!(yes.step, Step::In(_)));
    let other = last.filter(|yes| branch.is_some_and(|branch| branch.tip != yes.tip));
    Ok(other.map(|yes| Agreed {
        tip: yes.tip,
        at_ms: yes.agreed_at_ms,
    }))
}

/// Your no to `approval`: what you say is missing is written on the card by
/// whoever takes the answer.
pub fn no(tx: &mut Tx<'_>, approval: &Approval) -> Result<Approval, StoreError> {
    approvals::answer(tx, approval.id, &Resolution::yes_no(YesNo::No), "you")
}

fn card(conn: &Connection, number: i64) -> Result<Card, StoreError> {
    cards::get(conn, number)?.ok_or_else(|| StoreError::NotFound(format!("no card #{number}")))
}

/// The one of `runs`, all on `card`, that the ask is of: the last in which
/// its own bot, or its workflow, did what it was to. Without one, the last.
fn last_of<'r>(card: &Card, runs: &'r [Run]) -> Option<&'r Run> {
    let bot = card.assignee.as_ref().and_then(Who::bot);
    let is_its =
        |run: &Run| run.card == Some(card.number) || bot.is_some_and(|bot| run.bot == bot.as_str());
    let done = |run: &&Run| run.status == RunStatus::Completed && !run.mode.only_answers();
    let its = runs.iter().filter(done).rfind(|run| is_its(run));
    its.or(runs.last())
}

/// Why the work of card `number` didn't come in on your last yes, if its
/// `branch` is as it was then and `last` ended before. Of one you took back
/// it's only that its bot had its try: the rest may be mended since.
fn missed(
    conn: &Connection,
    number: i64,
    branch: Option<&DoneBranch>,
    last: Option<&Run>,
) -> Result<Option<Missed>, StoreError> {
    let yes = card_arrivals::of_card(conn, number)?;
    let yes = yes.filter(|yes| branch.is_some_and(|branch| branch.tip == yes.tip));
    Ok(yes.and_then(|yes| {
        let missed = yes.missed.filter(|_| yes.step == Step::Back)?;
        let ended = last.and_then(|run| run.finished_at_ms);
        let since = ended.is_some_and(|ended| ended > missed.at_ms);
        let of_this_yes = missed.at_ms >= yes.agreed_at_ms;
        (!since && (of_this_yes || missed.is_twice())).then_some(missed)
    }))
}

/// `missed` as an ask says it: what mends it, or that you can try again.
pub(super) fn or_again(mut missed: Missed) -> Missed {
    if let Cause::Other(trouble) = &mut missed.cause
        && let Some(mends) = &mut trouble.mends
    {
        mends.push_str(", or try again with `y`.");
    }
    missed
}

fn said(message: Message) -> LastSaid {
    LastSaid {
        bot: message.author,
        message: message.id,
        at_ms: message.ts_ms,
        text: message.text,
    }
}

/// Look in every factory, again and again and as soon as a run ends or you
/// refuse one, which cards nobody works on any more, and ask about them.
pub async fn keep_looking(daemon: Arc<Daemon>) {
    let mut ticks = tokio::time::interval(daemon.cfg.here.looks_every);
    ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    while !daemon.is_draining() {
        tokio::select! {
            _ = ticks.tick() => {}
            () = daemon.quieter.notified() => {}
        }
        for host in daemon.hosts() {
            if let Err(e) = look(&daemon, &host).await {
                tracing::error!(factory = %host.id, error = %e, "finished cards can't be looked at");
            }
        }
    }
}

/// Each card is looked at and asked about by itself: one that can't be
/// holds up no other, and is tried again at the next look.
async fn look(daemon: &Arc<Daemon>, host: &Arc<FactoryHost>) -> Result<(), StoreError> {
    let failed = |card: i64, error: &StoreError| {
        tracing::error!(card, %error, "whether a finished card is done can't be asked");
    };
    let mut quiet = Vec::new();
    for number in host.store.read(finished::due).await? {
        let read = move |c: &Connection| finished::to_ask_about(c, number);
        match host.store.read(read).await {
            Ok(card) => quiet.extend(card.map(|card| card.number)),
            Err(e) => failed(number, &e),
        }
    }
    if quiet.is_empty() {
        return Ok(());
    }
    let secrets = redaction::for_factory(daemon, host).await;
    let starter = match Starter::new(daemon, host, secrets) {
        Ok(starter) => Arc::new(starter),
        Err(why) => {
            tracing::warn!(%why, "finished cards wait until the factory can be used");
            return Ok(());
        }
    };
    for number in quiet {
        // What another bot left there too, so that you're shown all there
        // is. It's looked at again as you answer.
        if let Err(e) = left::answering(daemon, host, number).await {
            tracing::error!(card = number, error = %e, "what's in its copy isn't kept");
        }
        let starter = Arc::clone(&starter);
        let asks = move |tx: &mut Tx<'_>| starter.ask_once_quiet(tx, number);
        if let Err(e) = host.write(daemon.now_ms(), asks).await {
            failed(number, &e);
        }
    }
    Ok(())
}
