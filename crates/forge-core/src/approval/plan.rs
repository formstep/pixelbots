//! A project a bot proposes, whole, and a change it proposes to one (spec
//! §8.4, ADR 50).
//!
//! The bot says what the project is and which card comes after which: a
//! [`Proposed`]. [`work_out`] says what your yes would do: which cards start
//! at once, which wait and which stay in Backlog. The ask, a [`PlanAsk`],
//! holds both, so what you say yes to is what you were shown: whoever makes
//! it works it out again and compares the two.

use super::Was;
use crate::Slug;
use crate::board::Column;
use crate::new_bot::NewBot;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// The most cards a plan has.
pub const MAX_CARDS: usize = 20;

/// The most characters a plan's card says: you read all of them before your
/// yes.
pub const MAX_CARD_TEXT: usize = 4_000;

/// A project as a bot proposes it, with its first cards. It says nothing of
/// what your yes would do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proposed {
    /// The bot that proposes it.
    pub by: String,
    pub project: Slug,
    pub instructions: String,
    /// The bots it brings with it, which are among `bots`.
    pub new_bots: Vec<NewBot>,
    pub bots: Vec<Slug>,
    /// The folder it works in, by its name on this Mac, if in one.
    pub folder: Option<Slug>,
    pub cards: Vec<ProposedCard>,
    /// As [`PlanAsk::tainted`].
    pub tainted: bool,
}

/// A card of a project as its bot proposes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProposedCard {
    pub title: String,
    pub text: String,
    pub bot: Slug,
    pub placed: Placed,
}

/// A project a bot proposes, with its first cards, and what your yes does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlanAsk {
    /// The bot that proposes it.
    pub by: String,
    pub project: Slug,
    /// What every bot in it is told.
    pub instructions: String,
    /// The bots your yes makes with it. A plan from before a bot could
    /// propose one says none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub new_bots: Vec<NewBot>,
    pub bots: Vec<Slug>,
    /// The folder it works in, if in one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<PlanFolder>,
    /// Card 1 is the first. The board's own numbers come with your yes.
    pub cards: Vec<PlanCard>,
    pub pace: Pace,
    /// The routines your yes sets off. Always stored, also when it's none:
    /// a plan that doesn't say isn't taken for one that sets off nothing.
    pub sets_off: Vec<PlanSetsOff>,
    /// The run had read content from outside when it proposed it (spec
    /// §16.1): none of its cards starts, and they're marked.
    pub tainted: bool,
}

/// A folder of this Mac as you were shown it: under its name another may be
/// linked later.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlanFolder {
    pub name: Slug,
    pub path: PathBuf,
}

/// A routine that making a plan's cards sets off, by itself or as Forge
/// starts them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlanSetsOff {
    pub routine: Slug,
    /// What it starts, in words, as [`super::SetsOff::starts`].
    pub starts: String,
    /// The plan's cards it starts that on, by their numbers.
    pub cards: Vec<usize>,
}

/// A card of a plan, with what comes of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlanCard {
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    pub bot: Slug,
    /// The plan's cards that have to be done first, by their numbers.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub after: Vec<usize>,
    pub then: Then,
    /// What works on it, in words: `a run of developer`, or ``workflow
    /// `build` ``.
    pub work: String,
}

/// What your yes does with a plan's card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Then {
    /// It starts at once.
    Starts,
    /// It starts by itself once the cards before it are done.
    Waits,
    /// It's an idea: your yes doesn't start its bot.
    Backlog,
}

impl Then {
    /// Where the card is made.
    pub fn column(self) -> Column {
        match self {
            Self::Starts | Self::Waits => Column::Ready,
            Self::Backlog => Column::Backlog,
        }
    }
}

/// Whether a plan's cards may be worked on at the same time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pace {
    /// Each in its own copy of the repository, or with no files to share.
    SideBySide,
    /// They'd work in the same files, as the folder has no copies.
    OneByOne,
}

/// Where a bot would have a card of its plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Goes {
    #[default]
    Ready,
    Backlog,
}

/// Which cards a card comes after, and where it goes, as the bot says it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placed {
    pub goes: Goes,
    pub after: Vec<usize>,
}

/// Why a plan's cards can't come after each other as it says. A card is
/// told by its number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum OrderError {
    #[error("a plan has at most {MAX_CARDS} cards")]
    TooMany,
    #[error("card {0} comes after card {1}, which isn't in the plan")]
    Unknown(usize, usize),
    #[error("card {0} comes after itself, by way of the cards it waits for")]
    Circle(usize),
}

/// What comes of each card at `pace`: what it waits for, and what it does.
///
/// `tainted`, all of them go to Backlog, whatever the plan says. Where they
/// go one by one, each that starts work waits for the one before it too.
pub fn work_out(
    cards: &[Placed],
    pace: Pace,
    tainted: bool,
) -> Result<Vec<(Vec<usize>, Then)>, OrderError> {
    if cards.len() > MAX_CARDS {
        return Err(OrderError::TooMany);
    }
    let order = in_order(cards)?;
    let is_idea = |number: usize| tainted || cards[number - 1].goes == Goes::Backlog;
    let mut after: Vec<Vec<usize>> = cards.iter().map(|card| sorted(&card.after)).collect();
    if pace == Pace::OneByOne && !tainted {
        let mut before = None;
        for number in order.into_iter().filter(|n| !is_idea(*n)) {
            // The one before it is done only after all that it waited for.
            let waits = &mut after[number - 1];
            waits.retain(|n| is_idea(*n));
            waits.extend(before);
            waits.sort_unstable();
            before = Some(number);
        }
    }
    let then = |(at, after): (usize, Vec<usize>)| {
        let then = match after.as_slice() {
            _ if is_idea(at + 1) => Then::Backlog,
            [] => Then::Starts,
            _ => Then::Waits,
        };
        (after, then)
    };
    Ok(after.into_iter().enumerate().map(then).collect())
}

fn sorted(numbers: &[usize]) -> Vec<usize> {
    let mut sorted = numbers.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    sorted
}

/// The cards' numbers, each after those it waits for: those that wait for
/// no idea come first, as an idea may never be done, and then the lower.
fn in_order(cards: &[Placed]) -> Result<Vec<usize>, OrderError> {
    for (at, card) in cards.iter().enumerate() {
        let unknown = card.after.iter().find(|n| !(1..=cards.len()).contains(n));
        if let Some(&unknown) = unknown {
            return Err(OrderError::Unknown(at + 1, unknown));
        }
    }
    let mut order: Vec<usize> = Vec::with_capacity(cards.len());
    let mut held: Vec<usize> = Vec::new();
    let mut left: Vec<usize> = (1..=cards.len()).collect();
    while let Some(&first) = left.first() {
        let ready: Vec<usize> = left
            .iter()
            .copied()
            .filter(|n| cards[n - 1].after.iter().all(|a| order.contains(a)))
            .collect();
        let waits_for_idea = |n: usize| {
            let mut after = cards[n - 1].after.iter();
            after.any(|a| held.contains(a) || cards[a - 1].goes == Goes::Backlog)
        };
        let next = ready.into_iter().min_by_key(|&n| (waits_for_idea(n), n));
        let Some(next) = next else {
            return Err(OrderError::Circle(in_circle(cards, &left).unwrap_or(first)));
        };
        if waits_for_idea(next) {
            held.push(next);
        }
        order.push(next);
        left.retain(|&n| n != next);
    }
    Ok(order)
}

/// The lowest card among `left`, which wait for each other, that's in the
/// circle itself and doesn't only wait for one that is.
fn in_circle(cards: &[Placed], left: &[usize]) -> Option<usize> {
    let comes_back = |start: usize| {
        let (mut seen, mut next) = (Vec::new(), cards[start - 1].after.clone());
        while let Some(n) = next.pop() {
            if n == start {
                return true;
            }
            if !seen.contains(&n) {
                seen.push(n);
                next.extend(&cards[n - 1].after);
            }
        }
        false
    };
    left.iter().copied().find(|&n| comes_back(n))
}

impl PlanAsk {
    /// What was proposed, to work out again what a yes does.
    pub fn proposed(&self) -> Proposed {
        let cards = self.cards.iter().map(|card| ProposedCard {
            title: card.title.clone(),
            text: card.text.clone(),
            bot: card.bot.clone(),
            placed: Placed {
                goes: match card.then {
                    Then::Starts | Then::Waits => Goes::Ready,
                    Then::Backlog => Goes::Backlog,
                },
                after: card.after.clone(),
            },
        });
        Proposed {
            by: self.by.clone(),
            project: self.project.clone(),
            instructions: self.instructions.clone(),
            new_bots: self.new_bots.clone(),
            bots: self.bots.clone(),
            folder: self.folder.as_ref().map(|folder| folder.name.clone()),
            cards: cards.collect(),
            tainted: self.tainted,
        }
    }

    /// The cards' numbers, each after those it waits for, the lower first:
    /// the order they're made in. One in a circle is left out, as
    /// [`work_out`] refuses it.
    pub fn in_order(&self) -> Vec<usize> {
        let mut order: Vec<usize> = Vec::with_capacity(self.cards.len());
        let next = |order: &[usize]| {
            (1..=self.cards.len()).find(|n| {
                let after = &self.cards[n - 1].after;
                !order.contains(n) && after.iter().all(|a| order.contains(a))
            })
        };
        while let Some(number) = next(&order) {
            order.push(number);
        }
        order
    }

    /// What's asked, as a notice begins: `lead proposes the project
    /// csv-export`, `… and a new bot`, `… and 3 new bots`.
    pub fn what(&self) -> String {
        let with = match self.new_bots.len() {
            0 => String::new(),
            1 => " and a new bot".into(),
            more => format!(" and {more} new bots"),
        };
        format!("{} proposes the project {}{with}", self.by, self.project)
    }
}

/// A change a bot proposes to a project that's there: only what it would
/// change, as it is and as it would be. Its folder and columns are yours.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectChangeAsk {
    /// The bot that proposes it.
    pub by: String,
    pub project: Slug,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instructions: Option<Was<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bots: Option<Was<Vec<Slug>>>,
    /// As [`PlanAsk::tainted`].
    pub tainted: bool,
}

impl ProjectChangeAsk {
    /// What's asked, as a notice begins: `lead proposes a change to the
    /// project shop`.
    pub fn what(&self) -> String {
        format!(
            "{} proposes a change to the project {}",
            self.by, self.project
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Then::{Backlog, Starts, Waits};

    fn card(after: &[usize]) -> Placed {
        Placed {
            goes: Goes::Ready,
            after: after.to_vec(),
        }
    }

    fn idea(after: &[usize]) -> Placed {
        Placed {
            goes: Goes::Backlog,
            ..card(after)
        }
    }

    fn done(cards: &[Placed], pace: Pace) -> Vec<(Vec<usize>, Then)> {
        work_out(cards, pace, false).expect("it can be worked out")
    }

    #[test]
    fn cards_that_dont_wait_for_each_other_start_side_by_side() {
        let cards = [card(&[]), card(&[]), card(&[2, 1, 2]), idea(&[])];
        assert_eq!(
            done(&cards, Pace::SideBySide),
            [
                (vec![], Starts),
                (vec![], Starts),
                (vec![1, 2], Waits),
                (vec![], Backlog),
            ]
        );
    }

    #[test]
    fn without_copies_each_card_waits_for_the_one_before_it() {
        // 1 comes after 3, so 2 goes first.
        let cards = [card(&[3]), card(&[]), card(&[]), idea(&[2]), card(&[2])];
        assert_eq!(
            done(&cards, Pace::OneByOne),
            [
                (vec![3], Waits),
                (vec![], Starts),
                (vec![2], Waits),
                (vec![2], Backlog),
                (vec![1], Waits),
            ]
        );
    }

    /// An idea may never be done, so nothing else is held up by it.
    #[test]
    fn without_copies_what_waits_for_an_idea_comes_last() {
        let cards = [idea(&[]), card(&[1]), card(&[2]), card(&[])];
        assert_eq!(
            done(&cards, Pace::OneByOne),
            [
                (vec![], Backlog),
                (vec![1, 4], Waits),
                (vec![2], Waits),
                (vec![], Starts),
            ]
        );
    }

    #[test]
    fn after_reading_from_outside_every_card_goes_to_backlog() {
        for pace in [Pace::SideBySide, Pace::OneByOne] {
            let cards = [card(&[]), card(&[1]), card(&[]), idea(&[])];
            assert_eq!(
                work_out(&cards, pace, true),
                Ok(vec![
                    (vec![], Backlog),
                    (vec![1], Backlog),
                    (vec![], Backlog),
                    (vec![], Backlog),
                ])
            );
        }
    }

    /// A card waits only for one that's there already.
    #[test]
    fn a_plans_cards_are_made_after_those_they_wait_for() {
        let slug = |id: &str| Slug::new(id).expect("an id");
        let planned = |after: &[usize]| PlanCard {
            title: "Work".into(),
            text: String::new(),
            bot: slug("developer"),
            after: after.to_vec(),
            then: Waits,
            work: String::new(),
        };
        let mut plan = PlanAsk {
            by: "lead".into(),
            project: slug("shop"),
            instructions: String::new(),
            new_bots: Vec::new(),
            bots: Vec::new(),
            folder: None,
            cards: [&[4][..], &[], &[1, 2], &[]].map(planned).to_vec(),
            pace: Pace::SideBySide,
            sets_off: Vec::new(),
            tainted: false,
        };
        assert_eq!(plan.in_order(), [2, 4, 1, 3]);
        plan.cards[3].after = vec![3];
        assert_eq!(plan.in_order(), [2], "a circle is never made");
    }

    #[test]
    fn a_plan_whose_cards_cant_come_after_each_other_is_refused() {
        let none = |cards: &[Placed]| work_out(cards, Pace::SideBySide, false);
        assert_eq!(none(&[card(&[1])]), Err(OrderError::Circle(1)));
        // 1 only waits for the circle of 2 and 3.
        let circle = [card(&[2]), card(&[3]), card(&[2]), card(&[])];
        assert_eq!(none(&circle), Err(OrderError::Circle(2)));
        for unknown in [0, 3, usize::MAX] {
            let cards = [card(&[]), card(&[unknown])];
            assert_eq!(none(&cards), Err(OrderError::Unknown(2, unknown)));
        }
        let many = vec![card(&[]); MAX_CARDS];
        assert_eq!(none(&many).map(|all| all.len()), Ok(MAX_CARDS));
        let more = vec![card(&[]); MAX_CARDS + 1];
        assert_eq!(none(&more), Err(OrderError::TooMany));
        // Ideas are held to it as well.
        assert_eq!(none(&[idea(&[2]), idea(&[1])]), Err(OrderError::Circle(1)));
    }
}
