//! What becomes of a card once your yes brought its work in, or didn't
//! (spec §10.1). In one transaction the arrival ends, Forge says on the card
//! what came of it, and what follows starts: the card is in Done, or its
//! bot works on, or you're asked again.
//!
//! Bringing the work in is [`crate::copies::arriving`]'s.

use super::{Starter, Why, Work};
use crate::host::post_news;
use forge_core::approval::DoneChanged;
use forge_core::arrival::{Arrived, Cause, Missed, News, Next, Trouble};
use forge_core::board::Who;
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
        if is_done(tx, arrival.card)? {
            return Ok(Vec::new());
        }
        self.put_in_done(tx, arrival.card)
    }

    /// The work of `arrival` didn't come into the branch `onto`, because of
    /// `cause`: its bot works on, once, or you're asked. If you put the card
    /// in Done meanwhile neither is so, and it's only said. The runs that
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
        // What only you can mend stands where you're asked again, if you are.
        let is_the_bots = matches!(cause, Cause::Conflicts { .. } | Cause::Check { .. });
        let card = cards::get(tx.conn(), arrival.card)?;
        let in_done = card.as_ref().filter(|card| card.is_done());
        if is_the_bots || in_done.is_some() {
            let news = News::DidntComeIn {
                onto: onto.into(),
                to_do: in_done.map(|card| after_all(onto, &cause, has_a_bot(card))),
                why: cause,
                at_ms: missed.at_ms,
                again: missed.is_twice(),
            };
            self.news(tx, arrival.card, news)?;
        }
        if missed.next() == Next::WorksOn
            && let Some(card) = card
            && let Some(run) = self.comes_back(tx, &card)?
        {
            return Ok(vec![run]);
        }
        self.ask_again(tx, arrival.card, Again::Missed(missed))?;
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

    /// The branch of the card of `arrival` has other work than you said yes
    /// to, so that doesn't come into `onto`: you're asked again. The runs
    /// that starts are none.
    pub fn has_other_work(
        &self,
        tx: &mut Tx<'_>,
        arrival: &Arrival,
        onto: &str,
    ) -> Result<Vec<Run>, StoreError> {
        if !is_still(tx, arrival)? {
            return Ok(Vec::new());
        }
        // You aren't asked about it any more, so that's to be said.
        if is_done(tx, arrival.card)? {
            let cause = Cause::Other(Trouble {
                said: "its branch has other work than you said yes to".into(),
                ..Trouble::default()
            });
            return self.didnt_come_in(tx, arrival, onto, cause);
        }
        card_arrivals::take_back(tx, arrival.card)?;
        self.ask_again(tx, arrival.card, Again::OtherWork)?;
        Ok(Vec::new())
    }

    /// Ask you again whether card `number` is done, as it is now. If a bot
    /// works on it, you're asked once that's over instead, and one that you
    /// put in Done isn't asked about.
    pub fn ask_again(&self, tx: &mut Tx<'_>, number: i64, why: Again) -> Result<(), StoreError> {
        let Some(card) = cards::get(tx.conn(), number)? else {
            return Ok(());
        };
        if card.is_done() || !finished::is_quiet(tx.conn(), &card)? {
            return Ok(());
        }
        let (mut anew, last) = self.whether_done(tx.conn(), &card)?;
        match why {
            Again::Missed(missed) => anew.missed = Some(missed),
            Again::OtherWork => anew.changed = Some(DoneChanged::Commit),
            Again::TakenBack => {}
        }
        approvals::ask_done(tx, anew, last.as_ref()).map(drop)
    }

    /// Say `news` on card `number`.
    fn news(&self, tx: &mut Tx<'_>, number: i64, news: News) -> Result<(), StoreError> {
        let id = self.ids.new_uuid().to_string();
        let channel = Place::Card(number).to_string();
        post_news(tx, &id, &channel, &in_words(&news), news, None)
    }
}

/// Whether card `number` is in Done already.
fn is_done(tx: &Tx<'_>, number: i64) -> Result<bool, StoreError> {
    let card = cards::get(tx.conn(), number)?;
    Ok(card.is_some_and(|card| card.is_done()))
}

fn has_a_bot(card: &Card) -> bool {
    card.assignee
        .as_ref()
        .is_some_and(|who| who.bot().is_some())
}

/// How you bring in the work of a card in Done that `why` kept out of
/// `onto`: nothing asks you about it, so there's no `y` to say. A card that
/// `has_a_bot` not would start nobody in Ready.
fn after_all(onto: &str, why: &Cause, has_a_bot: bool) -> String {
    let first = match why {
        Cause::InTheWay { files } if files.len() == 1 => Some("Commit or stash it, then".into()),
        Cause::InTheWay { .. } => Some("Commit or stash them, then".into()),
        Cause::Gone => Some(format!("Once {onto} is back,")),
        Cause::Unlinked => Some("Link it again, then".into()),
        Cause::Other(trouble) => (trouble.mends.as_ref()).map(|mends| format!("{mends}, then")),
        Cause::Conflicts { .. } | Cause::Check { .. } => None,
    };
    let first = first.unwrap_or_else(|| "To bring it in,".into());
    let then = if has_a_bot {
        "move the card to Ready: its bot"
    } else {
        "give the card a bot and move it to Ready: the bot"
    };
    format!("{first} {then} goes on, and you're asked again.")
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
            let nothing = match why {
                Cause::Other(Trouble { moved: true, .. }) => "",
                _ => " Nothing of yours has changed.",
            };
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
                Cause::InTheWay { files } => format!(
                    "changes of yours that aren't committed are in the way in {}",
                    in_a_line(&files.join(", "))
                ),
                Cause::Gone => format!("the branch `{onto}` is gone"),
                Cause::Unlinked => "its folder isn't linked any more".into(),
                Cause::Other(trouble) => trouble.said.clone(),
            };
            format!("its work didn't come in: {why}.{nothing}")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Your branch may have moved all the same, and then Forge doesn't say
    /// that nothing has.
    #[test]
    fn work_that_isnt_in_says_that_nothing_changed_only_if_thats_so() {
        let says = |moved| {
            in_words(&News::DidntComeIn {
                onto: "main".into(),
                why: Cause::Other(Trouble {
                    said: "Git refused to merge it".into(),
                    moved,
                    ..Trouble::default()
                }),
                at_ms: 1,
                again: false,
                to_do: None,
            })
        };
        let why = "its work didn't come in: Git refused to merge it.";
        assert_eq!(says(true), why);
        assert_eq!(says(false), format!("{why} Nothing of yours has changed."));
    }

    #[test]
    fn a_card_in_done_says_how_its_work_comes_in_after_all_and_never_with_y() {
        let files = |n: usize| Cause::InTheWay {
            files: vec!["a.rs".into(); n],
        };
        let trouble = |mends: Option<&str>| {
            Cause::Other(Trouble {
                said: "x".into(),
                mends: mends.map(String::from),
                ..Trouble::default()
            })
        };
        let change = "Change it with `pixelbots folder change shop --check \"…\"`";
        for (why, first) in [
            (files(1), "Commit or stash it, then"),
            (files(2), "Commit or stash them, then"),
            (Cause::Gone, "Once main is back,"),
            (Cause::Unlinked, "Link it again, then"),
            (
                trouble(Some(change)),
                "Change it with `pixelbots folder change shop --check \"…\"`, then",
            ),
            (trouble(None), "To bring it in,"),
            (
                Cause::Conflicts {
                    files: vec!["a.rs".into()],
                    with: "aaa".into(),
                    unmarked: Vec::new(),
                },
                "To bring it in,",
            ),
        ] {
            let says =
                format!("{first} move the card to Ready: its bot goes on, and you're asked again.");
            assert_eq!(after_all("main", &why, true), says);
            let says = format!(
                "{first} give the card a bot and move it to Ready: the bot goes on, and you're \
                 asked again."
            );
            assert_eq!(after_all("main", &why, false), says);
        }
    }
}
