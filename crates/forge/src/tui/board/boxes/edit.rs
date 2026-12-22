//! `e`: a card's own fields in a form (spec §10.1). It sends only what you
//! changed, from the version you opened.
//!
//! A description is one text here: its line breaks show as `↵`, and a `↵`
//! in it is one.

use super::text;
use crate::tui::app::App;
use crate::tui::board::commands::STARTS;
use crate::tui::commands::Takes;
use crate::tui::completion::{Item, Kind};
use crate::tui::dialog::form::{BREAK, Field, Last};
use forge::cards::{at_work, list, numbers};
use forge::text::{all_of, clean};
use forge_proto::{Actor, CardColumn, CardEditParams, CardInfo, CardPriority, Set};
use std::collections::BTreeSet;

/// The card you're changing, as it was when the form opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    pub number: u64,
    version: u64,
    /// What each part held.
    was: Vec<String>,
}

/// A part of the form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Title,
    Description,
    Priority,
    Labels,
    Due,
    BlockedBy,
}

/// The parts, in the form's order.
const PARTS: [Part; 6] = [
    Part::Title,
    Part::Description,
    Part::Priority,
    Part::Labels,
    Part::Due,
    Part::BlockedBy,
];

impl Part {
    fn name(self) -> &'static str {
        match self {
            Self::Title => "title",
            Self::Description => "description",
            Self::Priority => "priority",
            Self::Labels => "labels",
            Self::Due => "due",
            Self::BlockedBy => "blocked by",
        }
    }

    /// Its name in the sentence that says what's saved.
    fn noun(self) -> &'static str {
        match self {
            Self::Due => "due date",
            Self::BlockedBy => "blockers",
            other => other.name(),
        }
    }

    fn takes(self) -> Takes {
        match self {
            Self::Title => Takes::Text("e.g. Export orders as CSV"),
            Self::Description => Takes::Lines("e.g. Keys rotate every month"),
            Self::Priority => Takes::One,
            Self::Labels => Takes::May("e.g. api, export"),
            Self::Due => Takes::May("e.g. 2026-12-31"),
            Self::BlockedBy => Takes::May("e.g. #60, #59"),
        }
    }

    /// What it holds for `card`.
    fn of(self, card: &CardInfo) -> String {
        match self {
            Self::Title => clean(&card.title),
            Self::Description => clean(&card.description).replace('\n', &BREAK.to_string()),
            Self::Priority => card.priority.as_str().to_string(),
            Self::Labels => clean(&card.labels.join(", ")),
            Self::Due => card.due.as_deref().map(clean).unwrap_or_default(),
            Self::BlockedBy => {
                let numbers = card.blocked_by.iter().map(|n| format!("#{n}"));
                numbers.collect::<Vec<_>>().join(", ")
            }
        }
    }
}

impl Edit {
    /// The form's state for `card` as it is now, and its parts.
    pub fn of(card: &CardInfo) -> (Self, Vec<Field>) {
        let was: Vec<String> = PARTS.iter().map(|part| part.of(card)).collect();
        let fields = PARTS
            .iter()
            .zip(&was)
            .map(|(part, holds)| Field::new(part.name(), part.takes()).holding(holds));
        let fields = fields.collect();
        let edit = Self {
            number: card.number,
            version: card.version,
            was,
        };
        (edit, fields)
    }

    /// The parts you changed, and what each holds now.
    fn changed(&self, fields: &[Field]) -> Vec<(usize, Part, String)> {
        let parts = PARTS.iter().enumerate();
        let parts = parts.map(|(at, part)| (at, *part, text(fields, at)));
        let differs = |(at, _, now): &(usize, Part, String)| now != self.was[*at].trim();
        parts.filter(differs).collect()
    }

    /// The last line: which parts are saved, and whether that starts work.
    pub fn last(&self, app: &App, fields: &[Field]) -> Last {
        let number = self.number;
        let changed = self.changed(fields);
        let nouns: Vec<&str> = changed.iter().map(|(_, part, _)| part.noun()).collect();
        let act = match nouns.as_slice() {
            [] => return Last::Same(format!("save #{number} · nothing changed yet")),
            few @ ([_] | [_, _] | [_, _, _]) => format!("save #{number}'s {}", all_of(few)),
            more => format!("save {} changes to #{number}", more.len()),
        };
        let blockers = changed.iter().find(|(_, part, _)| *part == Part::BlockedBy);
        let starts = blockers
            .and_then(|(_, _, now)| numbers(now).ok())
            .is_some_and(|now| self.starts(app, &now));
        let also = if starts {
            format!(" · {STARTS}")
        } else {
            String::new()
        };
        Last::Does(act + &also)
    }

    /// Whether waiting for the cards `now` starts it: in Ready with a bot,
    /// other cards to wait for do once they're all done (spec §10.1), unless
    /// what it started still goes. Named in another order they're the same.
    fn starts(&self, app: &App, now: &[u64]) -> bool {
        let Some(card) = app.board.card(self.number) else {
            return false;
        };
        let set = |numbers: &[u64]| numbers.iter().copied().collect::<BTreeSet<u64>>();
        let done = |number: &u64| {
            let card = app.board.card(*number);
            card.is_some_and(|card| card.column == CardColumn::Done)
        };
        card.column == CardColumn::Ready
            && matches!(card.assignee, Some(Actor::Bot(_)))
            && !at_work(card)
            && set(&card.blocked_by) != set(now)
            && now.iter().all(done)
    }

    /// The change to ask forged for; or the part that can't be read as it
    /// takes it, and why.
    pub fn change(&self, fields: &[Field]) -> Result<CardEditParams, (usize, String)> {
        let mut edit = unchanged(self.number, self.version);
        for (at, part, now) in self.changed(fields) {
            match part {
                Part::Title => edit.title = Some(now),
                Part::Description => edit.description = Some(now.replace(BREAK, "\n")),
                Part::Priority => edit.priority = Some(priority(&now).map_err(|why| (at, why))?),
                Part::Labels => edit.labels = Some(list(&now)),
                Part::Due if now.is_empty() => edit.due = Some(Set::Clear),
                Part::Due => edit.due = Some(Set::To(now)),
                Part::BlockedBy => {
                    edit.blocked_by = Some(numbers(&now).map_err(|why| (at, why))?);
                }
            }
        }
        Ok(edit)
    }
}

/// What the priority's list offers.
pub fn priorities() -> Vec<Item> {
    let item = |priority: &CardPriority| Item {
        from: 0,
        insert: priority.as_str().into(),
        label: priority.as_str().into(),
        about: String::new(),
        kind: Kind::Word,
    };
    CardPriority::ALL.iter().map(item).collect()
}

fn priority(text: &str) -> Result<CardPriority, String> {
    let named = CardPriority::ALL.iter().find(|p| p.as_str() == text);
    let named = named.copied();
    named.ok_or_else(|| "it's low, normal, high or urgent".into())
}

/// An edit of card `number` from `version` that changes nothing yet.
pub fn unchanged(number: u64, version: u64) -> CardEditParams {
    CardEditParams {
        factory: None,
        number,
        version,
        title: None,
        description: None,
        priority: None,
        labels: None,
        assignee: None,
        due: None,
        blocked_by: None,
        workflow: None,
    }
}

#[cfg(test)]
pub(crate) mod tests;
