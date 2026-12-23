//! The forms over the board (spec §10.1, §17.2): `a` makes a card, `e`
//! edits one and `@` says who one is for. What each says, offers and sends
//! is here; its keys and how it's drawn are every form's
//! (`tui::dialog::form`).
//!
//! A form is about the card as it was when it opened: it sends the version
//! you saw, so a card changed meanwhile is refused and not overwritten.
//! What `⏎` would start is read from the board as it is now.

mod edit;

pub use edit::unchanged;

use super::commands::{assigning, held_by, keeps, starts_when};
use super::{Board, BoardCall, Choice, assign_words};
use crate::tui::app::App;
use crate::tui::commands::Takes;
use crate::tui::completion::Item;
use crate::tui::dialog::form::{Field, Fills, Form, Head, Last};
use crate::tui::dialog::quotable;
use edit::Edit;
use forge::cards::{at_work, column};
use forge_proto::{CardColumn, CardInfo};

/// What a form over the board is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CardForm {
    /// A new card in this column, on the board of the project you stepped to.
    New(CardColumn, Option<String>),
    Assign(Assign),
    Edit(Edit),
}

/// Who a card is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Assign {
    number: u64,
    version: u64,
    title: String,
    /// The word for who had it when you were asked.
    had: String,
}

impl App {
    /// `a`: ask for the title of a card in the column the keys are on.
    pub(in crate::tui) fn ask_new_card(&mut self) {
        let new = CardForm::New(self.board.current_column(), self.board.picked.clone());
        let title = Field::new("title", Takes::Text("e.g. Export orders as CSV"));
        self.open_form(Form::new(Fills::Card(new), vec![title]));
    }

    /// `@`: ask who `card` is for, starting with who has it.
    pub(in crate::tui) fn ask_who(&mut self, card: &CardInfo) {
        let had = held_by(card).to_string();
        let mut who = Field::new("who", Takes::One);
        who.hint = format!("now {had}").into();
        let form = |who| {
            let assign = Assign {
                number: card.number,
                version: card.version,
                title: quotable(&card.title),
                had: had.clone(),
            };
            Form::new(Fills::Card(CardForm::Assign(assign)), vec![who])
        };
        // A bot that has left the factory can't be given it again.
        let offers = form(who.clone()).offers(self, 0);
        if offers.iter().any(|item| item.insert == had) {
            who.pick(&had);
        }
        self.open_form(form(who));
    }

    /// `e`: ask what of `card` to change.
    pub(in crate::tui) fn ask_edit(&mut self, card: &CardInfo) {
        let (edit, fields) = Edit::of(card);
        self.open_form(Form::new(Fills::Card(CardForm::Edit(edit)), fields));
    }
}

/// Where a new card goes, after what's said of it: `in in progress` would
/// stutter.
fn going_to(to: CardColumn) -> String {
    let name = column(to);
    match to {
        CardColumn::InProgress => format!(", {name}"),
        _ => format!(" in {name}"),
    }
}

impl CardForm {
    pub fn head(&self, app: &App) -> Head {
        match self {
            Self::New(to, _) => Head {
                title: format!("New card{}", going_to(*to)),
                under: match to {
                    CardColumn::Ready => "It starts once you give it to a bot.",
                    _ => NOT_READY,
                }
                .into(),
                ..Head::default()
            },
            Self::Assign(card) => Head {
                title: format!("Assign #{}", card.number),
                about: Some(card.title.clone()),
                under: app.board.card(card.number).map_or_else(String::new, given),
            },
            Self::Edit(card) => Head {
                title: format!("Edit #{}", card.number),
                ..Head::default()
            },
        }
    }

    /// What it does, until it's known what with.
    pub fn act(&self) -> String {
        match self {
            Self::New(..) => "make the card".into(),
            Self::Assign(card) => format!("assign #{}", card.number),
            Self::Edit(card) => format!("save #{}", card.number),
        }
    }

    /// The same while forged hasn't answered.
    pub fn doing(&self) -> &'static str {
        match self {
            Self::New(..) => "making",
            Self::Assign(_) => "assigning",
            Self::Edit(_) => "saving",
        }
    }

    /// The same for the footer.
    pub fn key(&self) -> &'static str {
        match self {
            Self::New(..) => "make it",
            Self::Assign(_) => "assign it",
            Self::Edit(_) => "save it",
        }
    }

    /// Whether `1`–`9` pick from its list.
    pub fn has_digits(&self) -> bool {
        matches!(self, Self::Assign(_))
    }

    /// The words its list offers.
    pub fn offers(&self, app: &App) -> Vec<Item> {
        match self {
            Self::New(..) => Vec::new(),
            Self::Assign(card) => assign_words(app, &[&card.number.to_string()]),
            Self::Edit(_) => edit::priorities(),
        }
    }

    /// Its last line, with nothing missing in `fields`.
    pub fn last(&self, app: &App, fields: &[Field]) -> Last {
        match self {
            Self::New(to, _) => Last::Does(format!("make the card{}", going_to(*to))),
            Self::Assign(card) => {
                let (number, who) = (card.number.to_string(), text(fields, 0));
                match keeps(&number, &card.had, &who) {
                    Some(same) => Last::Same(same),
                    None => Last::Does(assigning(app, &number, &who)),
                }
            }
            Self::Edit(card) => card.last(app, fields),
        }
    }

    /// What it asks forged for; or the part of `fields` that won't do, and
    /// why.
    pub fn call(&self, fields: &[Field]) -> Result<BoardCall, (usize, String)> {
        Ok(match self {
            Self::New(to, project) => BoardCall::Create {
                project: project.clone(),
                column: *to,
                title: text(fields, 0),
            },
            Self::Assign(card) => {
                let who = Choice::from(text(fields, 0).as_str());
                BoardCall::Edit(Board::assign(card.number, card.version, &who))
            }
            Self::Edit(card) => BoardCall::Edit(card.change(fields)?),
        })
    }
}

const NOT_READY: &str = "Nothing starts: it isn't in ready.";

/// What comes of giving `card` to a bot.
fn given(card: &CardInfo) -> String {
    match card.waits_for.as_slice() {
        _ if card.column != CardColumn::Ready => NOT_READY.into(),
        _ if at_work(card) => "Its run is still going: this starts no other.".into(),
        [] => "In ready: giving it to a bot starts it at once.".into(),
        waits => format!("It starts its bot or workflow {}.", starts_when(waits)),
    }
}

/// What's in the field `at`.
fn text(fields: &[Field], at: usize) -> String {
    fields.get(at).map(Field::text).unwrap_or_default()
}

#[cfg(test)]
pub(crate) mod tests;
