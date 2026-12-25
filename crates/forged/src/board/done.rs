//! `#80 is finished: done?` (spec §8.4, §10.1, ADR 46). Forge knows that a
//! card's work ended by itself, not that it's good, so it asks you.
//!
//! What you're asked about is fixed: the card at its version, and all that
//! its move to Done does ([`Starter::after_done`]), read again as you
//! answer. If either has changed, nothing you answered is done and you're
//! asked anew.
//!
//! Your yes ([`yes`]) and the move it leads to ([`Starter::put_in_done`]) are
//! apart, though one transaction does both today: once a card works in a
//! copy of its own (docs/design/card-copies.md), Forge brings its work in
//! between the two.

use super::{Ended, Starter};
use forge_core::approval::{
    AfterDone, DoneAsk, DoneBranch, LastSaid, Resolution, SetsOff, StartAsk, StaysAsk, YesNo,
};
use forge_core::board::columns::{BoardColumn, Spot};
use forge_core::board::{Column, Who};
use forge_core::chat::answers_on_card;
use forge_store::approvals::{self, Approval};
use forge_store::card_copies::{self, Copy};
use forge_store::cards::{self, By, Card};
use forge_store::runs::Run;
use forge_store::{Connection, StoreError, Tx, file_changes, messages, runs};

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
        if copy.as_ref().is_some_and(|copy| copy.problem.is_some()) {
            // What it left isn't on its branch, which the card says: you
            // write to its bot, and it works on.
            return Ok(());
        }
        let branch = copy.filter(Copy::has_work).map(|copy| DoneBranch {
            name: copy.branch,
            onto: copy.onto,
            changed: copy.changed,
        });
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
            branch,
            after: self.after_done(tx.conn(), card)?,
            changed: None,
        };
        approvals::ask_done(tx, asked, last)?;
        Ok(())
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

    /// Ask you anew if what `approval` asks isn't so any more: the card, or
    /// what its move to Done does. `None` if it is, and your answer to it
    /// counts.
    pub fn asked_anew(
        &self,
        tx: &mut Tx<'_>,
        approval: &Approval,
        ask: &DoneAsk,
    ) -> Result<Option<Approval>, StoreError> {
        let card = card(tx.conn(), ask.card)?;
        let after = self.after_done(tx.conn(), &card)?;
        let Some(changed) = ask.changed_since(card.version, &after) else {
            return Ok(None);
        };
        let anew = DoneAsk {
            version: card.version,
            title: card.title,
            after,
            changed: Some(changed),
            ..ask.clone()
        };
        approvals::ask_done_anew(tx, approval, anew).map(Some)
    }

    /// Put card `number`, which you said is done, in Done, and start what
    /// that starts: the runs to drive once the transaction is in.
    pub fn put_in_done(&self, tx: &mut Tx<'_>, number: i64) -> Result<Vec<Run>, StoreError> {
        let before = card(tx.conn(), number)?;
        let done = Spot::from(&self.done_column(&before));
        let after = cards::move_to(tx, number, before.version, done, By::You)?;
        self.after(tx, Some(&before), &after)
    }
}

/// Your yes to `approval`: the card is done. That's all it says: the move is
/// [`Starter::put_in_done`].
pub fn yes(tx: &mut Tx<'_>, approval: &Approval) -> Result<Approval, StoreError> {
    approvals::answer(tx, approval.id, &Resolution::yes_no(YesNo::Yes), "you")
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
