//! What becomes of a card once your yes brought its work in, or didn't
//! (spec §10.1). In one transaction the arrival ends, Forge says on the card
//! what came of it, and what follows starts: the card is in Done, or its
//! bot works on, or you're asked again.
//!
//! Bringing the work in is [`crate::copies::arriving`]'s.

use super::{Starter, Why, Work};
use crate::host::post_news;
use forge_core::approval::{Ask, DoneChanged};
use forge_core::arrival::{Arrived, Cause, Missed, News, Next};
use forge_core::board::{Column, Who};
use forge_core::chat::Place;
use forge_core::text::in_a_line;
use forge_store::approvals;
use forge_store::card_arrivals::{self, Arrival};
use forge_store::cards::{self, Card, finished};
use forge_store::runs::Run;
use forge_store::{StoreError, Tx};

/// Why you're asked again about a card you said yes to.
#[derive(Debug, Clone)]
pub enum Again {
    /// Its work didn't come in, and its bot can't do more about it.
    Missed(Missed),
    /// Its branch has other work than you said yes to.
    OtherWork,
    /// You took your yes back.
    TakenBack,
}

impl Starter {
    /// The work of `arrival` is in, as `came` says: its card is done. The
    /// runs that starts, to drive once the transaction is in.
    pub fn came_in(
        &self,
        tx: &mut Tx<'_>,
        arrival: &Arrival,
        came: Arrived,
    ) -> Result<Vec<Run>, StoreError> {
        if !is_still(tx, arrival)? {
            return Ok(Vec::new());
        }
        card_arrivals::arrived(tx, arrival.card, came.clone())?;
        self.news(tx, arrival.card, News::CameIn(came))?;
        let there = cards::get(tx.conn(), arrival.card)?;
        if there.is_some_and(|card| card.column == Column::Done) {
            return Ok(Vec::new());
        }
        self.put_in_done(tx, arrival.card)
    }

    /// The work of `arrival` didn't come into the branch `onto`, because of
    /// `cause`: its bot works on, once, or you're asked. The runs that
    /// starts.
    pub fn didnt_come_in(
        &self,
        tx: &mut Tx<'_>,
        arrival: &Arrival,
        onto: &str,
        cause: Cause,
    ) -> Result<Vec<Run>, StoreError> {
        let turn = arrival.turn.unwrap_or_default();
        let missed = card_arrivals::missed(tx, arrival.card, turn, cause.clone())?;
        let Some(missed) = missed else {
            return Ok(Vec::new());
        };
        // What only you can mend stands where you're asked again.
        if matches!(cause, Cause::Conflicts { .. } | Cause::Check { .. }) {
            let news = News::DidntComeIn {
                onto: onto.into(),
                why: cause,
                at_ms: missed.at_ms,
                again: missed.is_twice(),
            };
            self.news(tx, arrival.card, news)?;
        }
        if missed.next() == Next::WorksOn
            && let Some(card) = cards::get(tx.conn(), arrival.card)?
            && let Some(run) = self.comes_back(tx, &card)?
        {
            return Ok(vec![run]);
        }
        self.ask_again(tx, arrival, Again::Missed(missed))?;
        Ok(Vec::new())
    }

    /// A run of `card`'s own bot, for work that came back to it; `None` if
    /// it can't work on it.
    fn comes_back(&self, tx: &mut Tx<'_>, card: &Card) -> Result<Option<Run>, StoreError> {
        let Some(bot) = card.assignee.as_ref().and_then(Who::bot) else {
            return Ok(None);
        };
        if cards::not_workable(tx.conn(), card)?.is_some() {
            return Ok(None);
        }
        let started = self.start(tx, card, bot, Why::CameBack)?;
        Ok(started.ok().and_then(Work::run))
    }

    /// Ask you again whether the card of `arrival` is done, as it is now. If
    /// a bot works on it, you're asked once that's over instead.
    pub fn ask_again(
        &self,
        tx: &mut Tx<'_>,
        arrival: &Arrival,
        why: Again,
    ) -> Result<(), StoreError> {
        let card = cards::get(tx.conn(), arrival.card)?;
        if let Some(card) = card
            && !finished::is_quiet(tx.conn(), &card)?
        {
            return Ok(());
        }
        let was = approvals::get(tx.conn(), arrival.approval)?;
        let gone = || StoreError::NotFound(format!("no approval {}", arrival.approval));
        let was = was.ok_or_else(gone)?;
        let Ask::Done(asked) = &was.ask else {
            return Err(gone());
        };
        let mut anew = self.as_it_is(tx.conn(), asked)?;
        match why {
            Again::Missed(missed) => anew.missed = Some(missed),
            Again::OtherWork => (anew.missed, anew.changed) = (None, Some(DoneChanged::Commit)),
            // Why it didn't come in the time before stood until that yes, and
            // may be mended since. That its bot had its try stays true.
            Again::TakenBack => anew.missed = anew.missed.filter(Missed::is_twice),
        }
        approvals::ask_done_anew(tx, &was, anew).map(drop)
    }

    /// Say `news` on card `number`.
    fn news(&self, tx: &mut Tx<'_>, number: i64, news: News) -> Result<(), StoreError> {
        let id = self.ids.new_uuid().to_string();
        let channel = Place::Card(number).to_string();
        post_news(tx, &id, &channel, &in_words(&news), news, None)
    }
}

/// Whether the turn of `arrival` isn't over.
fn is_still(tx: &Tx<'_>, arrival: &Arrival) -> Result<bool, StoreError> {
    match arrival.turn {
        Some(turn) => card_arrivals::is_turn(tx.conn(), arrival.card, turn),
        None => Ok(false),
    }
}

/// `news` in a sentence, for whoever isn't shown more. What a check printed
/// isn't in it: that's a program's.
pub fn in_words(news: &News) -> String {
    match news {
        News::NotCommitted { why } => format!("not committed: {why}"),
        News::CameIn(Arrived {
            onto,
            merge,
            checks,
            ..
        }) => {
            let as_commit = merge.as_ref().map_or_else(String::new, |sha| {
                format!(" as {}", sha.get(..7).unwrap_or(sha))
            });
            let tested = match checks.as_slice() {
                [] => "not tested".to_string(),
                checks => format!("`{}` passed", checks.join("`, `")),
            };
            format!("its work is in `{onto}`{as_commit}; {tested}.")
        }
        News::DidntComeIn {
            onto, why, again, ..
        } => {
            let again = if *again { " again" } else { "" };
            let why = match why {
                Cause::Conflicts { files, .. } => {
                    format!(
                        "it conflicts with `{onto}`{again} in {}",
                        in_a_line(&files.join(", "))
                    )
                }
                Cause::Check {
                    command,
                    ran_out_ms: None,
                    ..
                } => format!("`{command}` failed{again}"),
                Cause::Check { command, .. } => format!("`{command}` ran out of time{again}"),
                // Said where you're asked again, not on the card.
                Cause::InTheWay { .. } | Cause::Gone | Cause::Unlinked | Cause::Other(_) => {
                    "you're asked again".into()
                }
            };
            format!("its work didn't come in: {why}. Nothing of yours has changed.")
        }
    }
}
