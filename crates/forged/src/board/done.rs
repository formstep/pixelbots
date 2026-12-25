//! `#80 is finished: done?` (spec §8.4, §10.1, ADR 46). Forge knows that a
//! card's work ended by itself, not that it's good, so it asks you.
//!
//! What you're asked about is fixed: the card at its version, the commit its
//! branch is at, and all that its move to Done does
//! ([`Starter::after_done`]), read again as you answer. If any has changed,
//! nothing you answered is done and you're asked anew.
//!
//! Your yes brings in the work that's on a branch ([`crate::copies::arriving`]),
//! and the card is in Done after that; any other is in Done at once
//! ([`Starter::yes`]).

use super::{Ended, Starter};
use forge_core::approval::{
    AfterDone, Agreed, DoneAsk, DoneBranch, DoneChanged, LastSaid, Resolution, SetsOff, StartAsk,
    StaysAsk, YesNo,
};
use forge_core::board::columns::{BoardColumn, Spot};
use forge_core::board::{Column, Who};
use forge_core::chat::answers_on_card;
use forge_core::config::Factory;
use forge_core::workflow::Workflow;
use forge_store::approvals::{self, Approval};
use forge_store::card_arrivals::{self, Step};
use forge_store::card_copies::{self, Copy};
use forge_store::cards::{self, By, Card};
use forge_store::runs::Run;
use forge_store::{Connection, StoreError, Tx, file_changes, messages, runs, workflow_runs};

impl Starter {
    /// Ask whether `card` is done, now that `ended` on it by itself; not if
    /// it's in Done already. Nothing else works on it: no work on a card
    /// starts while other work there goes on ([`cards::going`]).
    pub(super) fn ask_done(
        &self,
        tx: &mut Tx<'_>,
        card: &Card,
        ended: Ended<'_>,
    ) -> Result<(), StoreError> {
        if card.column == Column::Done {
            return Ok(());
        }
        let copy = card_copies::of_card(tx.conn(), card.number)?;
        if copy.is_some_and(|copy| copy.problem.is_some()) {
            // What it left isn't on its branch, which the card says: you
            // write to its bot, and it works on.
            return Ok(());
        }
        let branch = self.branch(tx.conn(), card.number)?;
        let (workflow, runs) = match ended {
            // Read again: it may have been marked since it was handed over.
            Ended::Run(run) => (None, Vec::from_iter(runs::get(tx.conn(), &run.id)?)),
            Ended::Workflow(workflow) => {
                let mut steps = runs::of_card(tx.conn(), card.number)?;
                steps.retain(|run| run.workflow_run.as_ref() == Some(&workflow.id));
                (Some(workflow.workflow.clone()), steps)
            }
        };
        let last = runs.last();
        let ids: Vec<&str> = runs.iter().map(|run| run.id.as_str()).collect();
        let asked = DoneAsk {
            card: card.number,
            version: card.version,
            title: card.title.clone(),
            workflow,
            said: last.map(|run| said(tx.conn(), run)).transpose()?.flatten(),
            tainted: runs.iter().any(|run| run.tainted),
            edited: file_changes::edited(tx.conn(), &ids)?,
            agreed: agreed(tx.conn(), card.number, branch.as_ref())?,
            branch,
            after: self.after_done(tx.conn(), card)?,
            changed: None,
            missed: None,
        };
        approvals::ask_done(tx, asked, last)?;
        Ok(())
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

    /// What `asked` asks, of its card as it is now.
    pub(super) fn as_it_is(
        &self,
        conn: &Connection,
        asked: &DoneAsk,
    ) -> Result<DoneAsk, StoreError> {
        let card = card(conn, asked.card)?;
        let branch = self.branch(conn, card.number)?;
        Ok(DoneAsk {
            version: card.version,
            after: self.after_done(conn, &card)?,
            title: card.title,
            changed: None,
            agreed: agreed(conn, card.number, branch.as_ref())?,
            branch,
            ..asked.clone()
        })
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

    /// Ask you anew if what `approval` asks isn't so any more: the card, the
    /// commit its work is at, or what its move to Done does. `None` if it
    /// is, and your answer to it counts.
    pub fn asked_anew(
        &self,
        tx: &mut Tx<'_>,
        approval: &Approval,
        ask: &DoneAsk,
    ) -> Result<Option<Approval>, StoreError> {
        let mut anew = self.as_it_is(tx.conn(), ask)?;
        anew.changed = ask.changed_since(anew.version, anew.branch.as_ref(), &anew.after);
        match anew.changed {
            None => return Ok(None),
            // What went wrong was with the other commit.
            Some(DoneChanged::Commit) => anew.missed = None,
            Some(DoneChanged::Card | DoneChanged::Starts) => {}
        }
        approvals::ask_done_anew(tx, approval, anew).map(Some)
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

/// What `run`'s bot wrote last in it.
fn said(conn: &Connection, run: &Run) -> Result<Option<LastSaid>, StoreError> {
    let last = messages::last_of(conn, &run.id)?;
    Ok(last.map(|message| LastSaid {
        bot: message.author,
        message: message.id,
        at_ms: message.ts_ms,
        text: message.text,
    }))
}
