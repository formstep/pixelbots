//! The form a slash command opens when words it needs are missing (spec
//! §6.4): a field to write in for each word that's yours, and a list to
//! pick from for each it offers. Sent, the command gets its words as if
//! you had typed them. The form stays open until forged answers, so a
//! refusal loses nothing you wrote.
//!
//! One rule for its keys: `⏎` acts on the line you're on. It leaves a
//! field for the next, picks a choice, and on the last line sends, once
//! you've had the time to read what that line says.

mod keys;

use crate::tui::app::{App, CARD_SETTLE, Msg, Request};
use crate::tui::commands::{Arg, Command, Says, Takes};
use crate::tui::completion::Item;
use crate::tui::composer::{Breaks, Writing};
use crate::tui::view;
use forge::text::all_of;
use std::time::Instant;

/// The words of a command, being filled in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Form {
    command: &'static Command,
    pub fields: Vec<Field>,
    /// The line the keys are on.
    pub at: Line,
    pub stage: Stage,
    /// Why it wasn't sent, or why forged didn't do it.
    pub refused: Option<Refused>,
    /// When `⏎` last came. One held down, or pressed twice, goes through
    /// the lines faster than you read them, and would send at the last.
    entered: Option<Instant>,
}

/// Why a form is still open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// The field with this number can't stay as it is.
    Field(usize, String),
    /// What the command, or forged, has against it.
    All(String),
}

/// One thing it takes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    pub name: &'static str,
    pub hint: &'static str,
    pub takes: Takes,
    pub filled: Filled,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Filled {
    /// What you've written.
    Written(Writing),
    /// The word you've picked of those offered.
    Picked(Option<String>),
}

/// A line the keys can be on. A choice is the word it stands for and not
/// its place, so that one that goes from the list moves nothing under your
/// keys.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
    /// The field with this number, to write in.
    Field(usize),
    /// A word the field with this number offers.
    Choice(usize, String),
    /// The last one: do it.
    Send,
}

impl Line {
    /// The field it belongs to.
    pub fn field(&self) -> Option<usize> {
        match self {
            Self::Field(at) | Self::Choice(at, _) => Some(*at),
            Self::Send => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stage {
    Asking,
    /// Sent as this, and forged hasn't answered.
    Sent(Box<Request>),
}

/// The last line: its words, and what `⏎` on it does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Last {
    /// Something it needs is missing: it goes to that.
    Needs(String),
    /// It's sent, to do what the words say.
    Does(String),
    /// It's sent already.
    Sent(String),
}

impl Last {
    pub fn words(&self) -> &str {
        match self {
            Self::Needs(words) | Self::Does(words) | Self::Sent(words) => words,
        }
    }
}

/// What came of a request that a form sent.
#[derive(Debug, Clone)]
pub struct Answered {
    pub request: Request,
    /// What the app would hear of it without a form.
    pub msg: Msg,
    /// Why it wasn't done, if it wasn't.
    pub refused: Option<String>,
}

/// The word an offer stands for.
pub fn offered(item: &Item) -> &str {
    item.insert.trim()
}

impl Field {
    /// What asks for `arg`: empty, or with nothing picked.
    fn of(arg: &Arg) -> Option<Self> {
        let filled = match arg.takes {
            Takes::One => Filled::Picked(None),
            Takes::Word(_) => Filled::Written(Writing::default()),
            Takes::Written => return None,
        };
        Some(Self {
            name: arg.name,
            hint: arg.hint,
            takes: arg.takes,
            filled,
        })
    }

    pub fn has(&self, word: &str) -> bool {
        matches!(&self.filled, Filled::Picked(Some(picked)) if picked == word)
    }

    fn is_empty(&self) -> bool {
        self.word().is_none()
    }

    /// What it gives the command: nothing if it's empty.
    fn word(&self) -> Option<String> {
        match &self.filled {
            Filled::Picked(word) => word.clone(),
            Filled::Written(writing) => {
                Some(writing.text().trim().to_string()).filter(|text| !text.is_empty())
            }
        }
    }
}

impl Form {
    /// The words `needs` names, asked for.
    fn new(command: &'static Command, needs: &[Arg]) -> Self {
        Self {
            command,
            fields: needs.iter().filter_map(Field::of).collect(),
            at: Line::Send,
            stage: Stage::Asking,
            refused: None,
            // The `⏎` that opens it is one of those it settles after.
            entered: Some(Instant::now()),
        }
    }

    /// What it says around its parts.
    pub fn says(&self) -> Option<&'static Says> {
        self.command.says()
    }

    /// The words it gives the command.
    pub fn words(&self) -> Vec<String> {
        self.fields.iter().filter_map(Field::word).collect()
    }

    /// The words the field `at` offers now, given the ones before it.
    pub fn offers(&self, app: &App, at: usize) -> Vec<Item> {
        let takes = self.fields.get(at).map(|field| field.takes);
        let (Some(Takes::One), Some(offers)) = (takes, self.command.offers) else {
            return Vec::new();
        };
        // One still empty holds its place.
        let before = self.fields.iter().take(at);
        let before: Vec<String> = before.map(|f| f.word().unwrap_or_default()).collect();
        let before: Vec<&str> = before.iter().map(String::as_str).collect();
        offers(app, &before)
    }

    /// Its lines, from the top.
    pub fn lines(&self, app: &App) -> Vec<Line> {
        let fields = self.fields.iter().enumerate().flat_map(|(at, field)| {
            if let Filled::Written(_) = field.filled {
                return vec![Line::Field(at)];
            }
            let offers = self.offers(app, at);
            let choice = |item: &Item| Line::Choice(at, offered(item).to_string());
            offers.iter().map(choice).collect()
        });
        fields.chain([Line::Send]).collect()
    }

    /// The first line of the field `at`, or the choice picked in it; after
    /// the last field, the line that sends.
    fn line_of(&self, app: &App, at: usize) -> Line {
        let lines = self.lines(app);
        let mut here = lines.iter().filter(|line| line.field() == Some(at));
        let picked =
            |line: &&Line| matches!(line, Line::Choice(at, word) if self.fields[*at].has(word));
        let chosen = here.clone().find(picked);
        chosen.or(here.next()).cloned().unwrap_or(Line::Send)
    }

    /// Move `by` lines, stopping at the ends: by the rows of the field
    /// you're in first.
    fn step(&mut self, app: &App, by: isize) {
        if let Line::Field(at) = self.at {
            let width = view::form_width(app);
            if let Filled::Written(writing) = &mut self.fields[at].filled
                && writing.step_row(by, width, Breaks::Marked)
            {
                return;
            }
        }
        let lines = self.lines(app);
        let at = lines.iter().position(|line| *line == self.at);
        // The choice you were on is gone: its field's first is next.
        let Some(at) = at else {
            self.at = self.line_of(app, self.at.field().unwrap_or(self.fields.len()));
            return;
        };
        let to = at.saturating_add_signed(by).min(lines.len() - 1);
        self.at = lines[to].clone();
    }

    /// Go to the next field, or the one before; after the line that sends
    /// comes the first again.
    fn step_field(&mut self, app: &App, by: isize) {
        let last = self.fields.len();
        let to = match self.at.field() {
            None if by > 0 => 0,
            at => at.unwrap_or(last).saturating_add_signed(by).min(last),
        };
        self.at = self.line_of(app, to);
    }

    /// The names of the fields still to fill in.
    pub fn needs(&self) -> Vec<&'static str> {
        let missing = self.fields.iter().filter(|field| field.is_empty());
        missing.map(|field| field.name).collect()
    }

    /// The first field that's still to fill in, and what to do about it.
    fn lacks(&self) -> Option<(usize, &'static str)> {
        let at = self.fields.iter().position(Field::is_empty)?;
        let why = match self.fields[at].filled {
            Filled::Picked(_) => "pick one",
            Filled::Written(_) => "it can't stay empty",
        };
        Some((at, why))
    }

    /// Put back what you picked that isn't offered any more. The first
    /// field that had some.
    fn drop_gone(&mut self, app: &App) -> Option<usize> {
        let mut first = None;
        for at in 0..self.fields.len() {
            let offers = self.offers(app, at);
            if let Filled::Picked(picked) = &mut self.fields[at].filled
                && let Some(word) = picked
                && !offers.iter().any(|item| offered(item) == word)
            {
                *picked = None;
                first.get_or_insert(at);
            }
        }
        first
    }

    /// The last line, as what you filled in has it now.
    pub fn last(&self) -> Last {
        let Some(says) = self.says() else {
            return Last::Does(String::new());
        };
        let needs = self.needs();
        if !needs.is_empty() {
            return Last::Needs(format!("{} · needs {}", says.act, all_of(&needs)));
        }
        let words = self.words();
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        let does = (says.ready)(&words);
        match (&self.stage, says.doing) {
            (Stage::Sent(_), Some(doing)) => Last::Sent(under_way(&does, doing)),
            _ => Last::Does(does),
        }
    }

    /// Fill in what you typed after the command's name, as far as it fits;
    /// what doesn't is left out, and returned.
    fn fill(&mut self, app: &App, typed: &[&str]) -> Vec<String> {
        let mut left = Vec::new();
        let mut typed = typed.iter().map(|word| word.trim_start_matches(['#', '@']));
        for at in 0..self.fields.len() {
            let Some(word) = typed.next().map(String::from) else {
                break;
            };
            let offers = self.offers(app, at);
            match &mut self.fields[at].filled {
                Filled::Written(writing) => *writing = word.into(),
                Filled::Picked(picked) if offers.iter().any(|item| offered(item) == word) => {
                    *picked = Some(word);
                }
                Filled::Picked(_) => left.push(word),
            }
        }
        left.extend(typed.map(String::from));
        left
    }

    /// Whether `⏎` comes soon after the one before it, that opened the
    /// form or went on from a line of it: that one isn't meant to send.
    fn hurried(&mut self) -> bool {
        let before = self.entered.replace(Instant::now());
        before.is_some_and(|at| at.elapsed() < CARD_SETTLE)
    }
}

/// What a last line `does`, once it's sent: `stopping run #7…`.
fn under_way(does: &str, doing: &str) -> String {
    let act = does.split(" · ").next().unwrap_or_default();
    let rest = act.split_once(' ').map_or("", |(_, rest)| rest);
    format!("{doing} {rest}…")
}

#[cfg(test)]
pub(crate) mod tests;
