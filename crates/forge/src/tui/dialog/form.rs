//! The form a slash command opens when words it needs are missing (spec
//! §6.4), and the ones over the board: a field to write in for each word
//! that's yours, and a list to pick from for each it offers. Sent, a
//! command gets its words as if you had typed them. The form stays open
//! until forged answers, so a refusal loses nothing you wrote.
//!
//! One rule for its keys: `⏎` acts on the line you're on. It leaves a
//! field for the next, picks a choice, and on the last line sends, once
//! you've had the time to read what that line says.

mod keys;

use crate::tui::app::{App, CARD_SETTLE, Msg, Request};
use crate::tui::board::CardForm;
use crate::tui::commands::{Arg, Command, Says, Takes};
use crate::tui::completion::Item;
use crate::tui::composer::{Breaks, Writing};
use crate::tui::view;
use forge::text::all_of;
use std::borrow::Cow;
use std::time::Instant;

/// What you're asked for, being filled in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Form {
    pub fills: Fills,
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

/// What a form is filled in for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fills {
    /// A command's words. What it says and does is about the channel that
    /// was open when it was.
    Command {
        command: &'static Command,
        channel: String,
    },
    /// A card, over the board.
    Card(CardForm),
}

/// What a form says above its parts.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Head {
    /// The whole action.
    pub title: String,
    /// The card it's about by its own title, which a bot may have written.
    pub about: Option<String>,
    /// What comes of it, in a sentence; empty when the title says it all.
    pub under: String,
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
    pub hint: Cow<'static, str>,
    pub takes: Takes,
    pub filled: Filled,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Filled {
    /// What you've written.
    Written(Writing),
    /// The words you've picked of those offered.
    Picked(Vec<String>),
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
    /// Nothing would change: it closes the form.
    Same(String),
    /// It's sent, to do what the words say.
    Does(String),
    /// It's sent already.
    Sent(String),
}

impl Last {
    pub fn words(&self) -> &str {
        match self {
            Self::Needs(words) | Self::Same(words) | Self::Does(words) | Self::Sent(words) => words,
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

/// The mark a line break shows as in a field that takes several lines, and
/// what one is in its text: a row of its own would push the other fields
/// out of view.
pub const BREAK: char = '↵';

/// The most parts a form has with their names above them. With more, they
/// stand beside.
const FEW: usize = 3;

/// The word an offer stands for.
pub fn offered(item: &Item) -> &str {
    item.insert.trim()
}

impl Field {
    /// One that's empty, or has nothing picked.
    pub fn new(name: &'static str, takes: Takes) -> Self {
        let filled = match takes {
            Takes::One | Takes::Several => Filled::Picked(Vec::new()),
            Takes::Word(_)
            | Takes::Text(_)
            | Takes::May(_)
            | Takes::Lines(_)
            | Takes::Purpose(_)
            | Takes::Written => Filled::Written(Writing::default()),
        };
        Self {
            name,
            hint: "".into(),
            takes,
            filled,
        }
    }

    fn of(arg: &Arg) -> Option<Self> {
        let hint = arg.hint.into();
        let field = Self::new(arg.name, arg.takes);
        (arg.takes != Takes::Written).then_some(Self { hint, ..field })
    }

    /// The field with `text` written in it, or picked.
    #[must_use]
    pub fn holding(mut self, text: &str) -> Self {
        match &mut self.filled {
            Filled::Written(writing) => *writing = text.into(),
            Filled::Picked(words) => *words = vec![text.to_string()],
        }
        self
    }

    /// What's written in it, or picked.
    pub fn text(&self) -> String {
        match &self.filled {
            Filled::Written(writing) => writing.text().trim().to_string(),
            Filled::Picked(words) => words.concat(),
        }
    }

    pub fn has(&self, word: &str) -> bool {
        matches!(&self.filled, Filled::Picked(words) if words.iter().any(|w| w == word))
    }

    fn is_empty(&self) -> bool {
        match &self.filled {
            Filled::Written(writing) => writing.text().trim().is_empty(),
            Filled::Picked(words) => words.is_empty(),
        }
    }

    /// Whether it has to be filled in and isn't.
    fn is_missing(&self) -> bool {
        let may_be = matches!(
            self.takes,
            Takes::Purpose(_) | Takes::May(_) | Takes::Lines(_)
        );
        !may_be && self.is_empty()
    }

    /// Pick `word`, or put it back; of those that take one, only it.
    pub fn pick(&mut self, word: &str) {
        let (had, one) = (self.has(word), self.takes == Takes::One);
        let Filled::Picked(words) = &mut self.filled else {
            return;
        };
        if one {
            words.clear();
        }
        if had && !one {
            words.retain(|w| w != word);
        } else {
            words.push(word.to_string());
        }
    }

    /// What it gives the command: nothing if it's empty.
    fn words(&self) -> Vec<String> {
        match &self.filled {
            _ if self.is_empty() => Vec::new(),
            Filled::Picked(words) => words.clone(),
            Filled::Written(writing) => {
                let text = writing.text().trim().to_string();
                match self.takes {
                    Takes::Purpose(_) => vec![":".into(), text],
                    _ => vec![text],
                }
            }
        }
    }
}

impl Form {
    /// One that's just open, the keys on its first line.
    pub fn new(fills: Fills, fields: Vec<Field>) -> Self {
        Self {
            fills,
            fields,
            at: Line::Send,
            stage: Stage::Asking,
            refused: None,
            entered: None,
        }
    }

    pub fn head(&self, app: &App) -> Head {
        match &self.fills {
            Fills::Command { command, channel } => {
                let says = command.says();
                says.map_or_else(Head::default, |says| says.head(app, channel))
            }
            Fills::Card(card) => card.head(app),
        }
    }

    /// What `⏎` does on the last line, for the footer.
    pub fn key(&self) -> &'static str {
        match &self.fills {
            Fills::Command { command, .. } => command.says().map_or("", |says| says.key),
            Fills::Card(card) => card.key(),
        }
    }

    /// Whether the names of its parts stand beside them. What's wrong with
    /// one is then said under the last line.
    pub fn has_names_beside(&self) -> bool {
        self.fields.len() > FEW
    }

    /// Whether `1`–`9` pick from its list.
    pub fn has_digits(&self) -> bool {
        matches!(&self.fills, Fills::Card(card) if card.has_digits())
    }

    /// The words it gives the command.
    pub fn words(&self) -> Vec<String> {
        self.fields.iter().flat_map(Field::words).collect()
    }

    /// The words the field `at` offers now, given the ones before it.
    pub fn offers(&self, app: &App, at: usize) -> Vec<Item> {
        let takes = self.fields.get(at).map(|field| field.takes);
        let Some(Takes::One | Takes::Several) = takes else {
            return Vec::new();
        };
        let offers = match &self.fills {
            Fills::Command { command, .. } => command.offers,
            Fills::Card(card) => return card.offers(app),
        };
        let Some(offers) = offers else {
            return Vec::new();
        };
        // One still empty holds its place.
        let before = self.fields.iter().take(at).flat_map(|field| {
            let words = field.words();
            if words.is_empty() {
                vec![String::new()]
            } else {
                words
            }
        });
        let before: Vec<String> = before.collect();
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
        let one = self.fields.get(at).is_some_and(|f| f.takes == Takes::One);
        let chosen = here.clone().find(picked).filter(|_| one);
        chosen.or(here.next()).cloned().unwrap_or(Line::Send)
    }

    /// Move `by` lines, stopping at the ends: by the rows of the field
    /// you're in first.
    fn step(&mut self, app: &App, by: isize) {
        if let Line::Field(at) = self.at {
            let width = view::form_width(app, self);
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
        let missing = self.fields.iter().filter(|field| field.is_missing());
        missing.map(|field| field.name).collect()
    }

    /// The first field that's still to fill in, and what to do about it.
    fn lacks(&self) -> Option<(usize, &'static str)> {
        let at = self.fields.iter().position(Field::is_missing)?;
        let why = match self.fields[at].takes {
            Takes::One => "pick one",
            Takes::Several => "tick one or more",
            _ => "it can't stay empty",
        };
        Some((at, why))
    }

    /// Say why it isn't sent, with the keys on the field that's about.
    fn refuse(&mut self, app: &App, why: Refused) {
        if let Refused::Field(at, _) = &why {
            self.at = self.line_of(app, *at);
        }
        self.refused = Some(why);
    }

    /// Put back what you picked that isn't offered any more. The first
    /// field that had some, and what it lost.
    fn drop_gone(&mut self, app: &App) -> Option<(usize, String)> {
        let mut first = None;
        for at in 0..self.fields.len() {
            let offers = self.offers(app, at);
            let Filled::Picked(words) = &mut self.fields[at].filled else {
                continue;
            };
            let offered = |word: &String| offers.iter().any(|item| offered(item) == word);
            let (stay, gone): (Vec<_>, Vec<_>) = words.drain(..).partition(offered);
            *words = stay;
            let why = match (gone.as_slice(), words.as_slice()) {
                ([], _) => continue,
                (_, []) => "what you picked is gone; pick again".to_string(),
                (gone, _) => format!("{} is gone; the rest stay ticked", gone.join(", ")),
            };
            first.get_or_insert((at, why));
        }
        first
    }

    /// The last line, as what you filled in and the app have it now.
    pub fn last(&self, app: &App) -> Last {
        let needs = self.needs();
        let last = match &self.fills {
            _ if !needs.is_empty() => {
                Last::Needs(format!("{} · needs {}", self.act(), all_of(&needs)))
            }
            Fills::Command { command, channel } => {
                let words = self.words();
                let words: Vec<&str> = words.iter().map(String::as_str).collect();
                let last = |says: &Says| says.last(app, &words, channel);
                command.says().map_or(Last::Does(String::new()), last)
            }
            Fills::Card(card) => card.last(app, &self.fields),
        };
        match (&self.stage, self.doing()) {
            (Stage::Sent(_), Some(doing)) => Last::Sent(under_way(last.words(), doing)),
            _ => last,
        }
    }

    /// What it does, until it's known what with.
    fn act(&self) -> Cow<'static, str> {
        match &self.fills {
            Fills::Command { command, .. } => command.says().map_or("", |says| says.act).into(),
            Fills::Card(card) => card.act().into(),
        }
    }

    /// What it's `making` while forged hasn't answered. `None` where the
    /// form closes at once.
    fn doing(&self) -> Option<&'static str> {
        match &self.fills {
            Fills::Command { command, .. } => command.says()?.doing,
            Fills::Card(card) => Some(card.doing()),
        }
    }

    /// Fill in what you typed after the command's name, as far as it fits;
    /// what doesn't is left out, and returned.
    fn fill(&mut self, app: &App, typed: &[&str]) -> Vec<String> {
        let mut left = Vec::new();
        let has_purpose = |field: &Field| matches!(field.takes, Takes::Purpose(_));
        let colon = typed.iter().position(|word| *word == ":");
        let (typed, about) = match colon.filter(|_| self.fields.iter().any(has_purpose)) {
            Some(at) => (&typed[..at], typed[at + 1..].join(" ")),
            None => (typed, String::new()),
        };
        let mut typed = typed.iter().map(|word| word.trim_start_matches(['#', '@']));
        for at in 0..self.fields.len() {
            let offers = self.offers(app, at);
            let mut fits = |word: &&str| {
                let fits = offers.iter().any(|item| offered(item) == *word);
                if !fits {
                    left.push((*word).to_string());
                }
                fits
            };
            let words: Vec<String> = match self.fields[at].takes {
                Takes::Several => typed.by_ref().filter(fits).map(String::from).collect(),
                Takes::One => {
                    let word = typed.next().filter(&mut fits);
                    word.map(String::from).into_iter().collect()
                }
                Takes::Word(_) => typed.next().map(String::from).into_iter().collect(),
                Takes::Text(_) | Takes::May(_) | Takes::Lines(_) => {
                    vec![typed.by_ref().collect::<Vec<_>>().join(" ")]
                }
                Takes::Purpose(_) => vec![about.clone()],
                Takes::Written => Vec::new(),
            };
            match &mut self.fields[at].filled {
                Filled::Picked(picked) => *picked = words,
                Filled::Written(writing) => *writing = words.concat().into(),
            }
        }
        left.extend(typed.map(String::from));
        left
    }

    /// Start its first field with `now`, if you typed nothing for it;
    /// whether it did.
    fn start_with(&mut self, now: String) -> bool {
        let Some(first) = self.fields.first_mut() else {
            return false;
        };
        let starts = first.is_empty() && !now.is_empty();
        if let (true, Filled::Written(writing)) = (starts, &mut first.filled) {
            *writing = now.into();
        }
        starts
    }

    /// The text of the field you're in, if it takes several lines.
    fn lines_here(&mut self) -> Option<&mut Writing> {
        let field = self.fields.get_mut(self.at.field()?)?;
        match (&mut field.filled, field.takes) {
            (Filled::Written(writing), Takes::Lines(_)) => Some(writing),
            _ => None,
        }
    }

    /// Whether `⏎` comes soon after the one before it, that opened the
    /// form or went on from a line of it: that one isn't meant to send.
    fn hurried(&mut self) -> bool {
        let before = self.entered.replace(Instant::now());
        before.is_some_and(|at| at.elapsed() < CARD_SETTLE)
    }
}

/// What a last line `does`, once it's sent: `making #releases…`.
fn under_way(does: &str, doing: &str) -> String {
    let act = does.split(" · ").next().unwrap_or_default();
    let rest = act.split_once(' ').map_or("", |(_, rest)| rest);
    format!("{doing} {rest}…")
}

#[cfg(test)]
pub(crate) mod tests;
