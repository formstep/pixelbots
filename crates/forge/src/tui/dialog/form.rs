//! The form a slash command opens when words it needs are missing (spec
//! §6.4): a field to write in for each word that's yours, and a list to
//! pick from for each the command offers. Sent, it gives the command its
//! words, as if you had typed them, and stays open until forged answers,
//! so a refusal loses nothing you wrote.
//!
//! One rule for its keys: `⏎` acts on the line you're on. It leaves a
//! field for the next, picks a choice, and on the last line sends.

use super::Dialog;
use crate::tui::app::{App, Effect, Msg, Request};
use crate::tui::commands::{Arg, Command, Takes};
use crate::tui::completion::Item;
use crate::tui::composer::{Edit, Writing};
use crate::tui::keys::held;
use crate::tui::spots::List;
use ratatui::crossterm::event::{KeyCode, KeyEvent};

/// A command's words, being filled in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Form {
    pub command: &'static Command,
    pub fields: Vec<Field>,
    /// The line the keys are on.
    pub at: Line,
    pub stage: Stage,
    /// Why it wasn't sent, or why forged didn't do it.
    pub refused: Option<String>,
}

/// One thing the command takes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    pub name: &'static str,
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
    fn of(arg: &Arg) -> Option<Self> {
        let filled = match arg.takes {
            Takes::Word(_) | Takes::Text(_) | Takes::Purpose(_) => {
                Filled::Written(Writing::default())
            }
            Takes::One | Takes::Several => Filled::Picked(Vec::new()),
            Takes::Written => return None,
        };
        Some(Self {
            name: arg.name,
            takes: arg.takes,
            filled,
        })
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

    /// Pick `word`, or put it back; of those that take one, only it.
    fn pick(&mut self, word: &str) {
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
    /// The words it gives the command.
    pub fn words(&self) -> Vec<String> {
        self.fields.iter().flat_map(Field::words).collect()
    }

    /// The words the field `at` offers now, given the ones before it.
    pub fn offers(&self, app: &App, at: usize) -> Vec<Item> {
        let takes = self.fields.get(at).map(|field| field.takes);
        let (Some(offers), Some(Takes::One | Takes::Several)) = (self.command.offers, takes) else {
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

    /// Move `by` lines, stopping at the ends.
    fn step(&mut self, app: &App, by: isize) {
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

    /// Go to the next field, or the one before.
    fn step_field(&mut self, app: &App, by: isize) {
        let last = self.fields.len();
        let at = self.at.field().unwrap_or(last);
        self.at = self.line_of(app, at.saturating_add_signed(by).min(last));
    }

    /// The first field that can't stay as it is, and why.
    fn lacks(&self, app: &App) -> Option<(usize, &'static str)> {
        self.fields.iter().enumerate().find_map(|(at, field)| {
            let offers = self.offers(app, at);
            let gone = |word: &String| !offers.iter().any(|item| offered(item) == word);
            let why = match &field.filled {
                Filled::Written(_) if matches!(field.takes, Takes::Purpose(_)) => return None,
                Filled::Written(_) => field.is_empty().then_some("this can't stay empty"),
                Filled::Picked(words) if words.iter().any(gone) => {
                    Some("one you picked is gone from the list; pick again")
                }
                Filled::Picked(_) if field.takes == Takes::Several => {
                    field.is_empty().then_some("tick at least one")
                }
                Filled::Picked(_) => field.is_empty().then_some("pick one"),
            };
            why.map(|why| (at, why))
        })
    }

    /// Fill in what you typed after the command's name, as far as it fits.
    fn fill(&mut self, app: &App, typed: &[&str]) {
        let has_purpose = |field: &Field| matches!(field.takes, Takes::Purpose(_));
        let colon = typed.iter().position(|word| *word == ":");
        let (typed, about) = match colon.filter(|_| self.fields.iter().any(has_purpose)) {
            Some(at) => (&typed[..at], typed[at + 1..].join(" ")),
            None => (typed, String::new()),
        };
        let mut typed = typed.iter().map(|word| word.trim_start_matches(['#', '@']));
        for at in 0..self.fields.len() {
            let offers = self.offers(app, at);
            let fits = |word: &&str| offers.iter().any(|item| offered(item) == *word);
            let words: Vec<String> = match self.fields[at].takes {
                Takes::Several => typed.by_ref().filter(fits).map(String::from).collect(),
                Takes::One => typed
                    .next()
                    .filter(fits)
                    .map(String::from)
                    .into_iter()
                    .collect(),
                Takes::Word(_) => typed.next().map(String::from).into_iter().collect(),
                Takes::Text(_) => vec![typed.by_ref().collect::<Vec<_>>().join(" ")],
                Takes::Purpose(_) => vec![about.clone()],
                Takes::Written => Vec::new(),
            };
            match &mut self.fields[at].filled {
                Filled::Picked(picked) => *picked = words,
                Filled::Written(writing) => *writing = words.concat().into(),
            }
        }
    }
}

impl App {
    /// Ask for the words `command` needs and `typed` lacks. With nothing
    /// to pick for one of them, it can't run now, and that's said instead.
    pub(in crate::tui) fn ask_for(
        &mut self,
        command: &'static Command,
        needs: &'static [Arg],
        typed: &[&str],
    ) {
        let mut form = Form {
            command,
            fields: needs.iter().filter_map(Field::of).collect(),
            at: Line::Send,
            stage: Stage::Asking,
            refused: None,
        };
        form.fill(self, typed);
        let picks = |field: &Field| matches!(field.filled, Filled::Picked(_));
        let nothing = |at| picks(&form.fields[at]) && form.offers(self, at).is_empty();
        if (0..form.fields.len()).any(nothing) {
            self.note(&format!("there's nothing /{} could take now", command.name));
            return;
        }
        let first = form.lacks(self).map_or(form.fields.len(), |(at, _)| at);
        form.at = form.line_of(self, first);
        self.spots.scrolled(List::Form, 0);
        self.dialog = Some(Dialog::Form(form));
    }

    /// A key while a form is open.
    pub(in crate::tui) fn form_key(&mut self, key: KeyEvent) -> Vec<Effect> {
        let Some(Dialog::Form(mut form)) = self.dialog.take() else {
            return Vec::new();
        };
        if key.code == KeyCode::Esc {
            return Vec::new();
        }
        // Sent, what you wrote stays as it was sent.
        if form.stage == Stage::Asking {
            match key.code {
                KeyCode::Up => form.step(self, -1),
                KeyCode::Down => form.step(self, 1),
                KeyCode::Tab => form.step_field(self, 1),
                KeyCode::BackTab => form.step_field(self, -1),
                KeyCode::Enter if held(key) => {}
                KeyCode::Enter if form.at == Line::Send => return self.send_form(form),
                KeyCode::Enter => self.act_on_line(&mut form),
                _ => self.write_in(&mut form, key),
            }
        }
        self.dialog = Some(Dialog::Form(form));
        Vec::new()
    }

    /// `⏎` on a field or a choice.
    fn act_on_line(&self, form: &mut Form) {
        form.refused = None;
        match form.at.clone() {
            Line::Choice(at, word) => {
                form.fields[at].pick(&word);
                if form.fields[at].takes == Takes::One {
                    form.step_field(self, 1);
                }
            }
            Line::Field(at) => match form.lacks(self) {
                Some((lacks, why)) if lacks == at => form.refused = Some(why.into()),
                _ => form.step_field(self, 1),
            },
            Line::Send => {}
        }
    }

    /// Any other key: a letter in a field, `space` on a choice.
    fn write_in(&self, form: &mut Form, key: KeyEvent) {
        match &form.at {
            Line::Field(at) => {
                let Some(edit) = Edit::of(key) else {
                    return;
                };
                if let Filled::Written(writing) = &mut form.fields[*at].filled {
                    writing.edit(edit);
                    form.refused = None;
                }
            }
            Line::Choice(..) if key.code == KeyCode::Char(' ') && !held(key) => {
                self.act_on_line(form);
            }
            Line::Choice(..) | Line::Send => {}
        }
    }

    /// Text you pasted, in the field you're in; whether it went there.
    pub(in crate::tui) fn form_pasted(&mut self, line: &str) -> bool {
        let Some(Dialog::Form(form)) = &mut self.dialog else {
            return false;
        };
        let (Line::Field(at), Stage::Asking) = (&form.at, &form.stage) else {
            return false;
        };
        let Filled::Written(writing) = &mut form.fields[*at].filled else {
            return false;
        };
        line.chars().for_each(|c| writing.insert(c));
        form.refused = None;
        true
    }

    /// The line you clicked: the keys are on it, and a choice is picked or
    /// put back. The one that sends waits for its `⏎`.
    pub(in crate::tui) fn click_form(&mut self, line: Line) {
        let Some(Dialog::Form(mut form)) = self.dialog.take() else {
            return;
        };
        if form.stage == Stage::Asking && form.lines(self).contains(&line) {
            let choice = matches!(line, Line::Choice(..));
            form.at = line;
            if choice {
                self.act_on_line(&mut form);
            }
        }
        self.dialog = Some(Dialog::Form(form));
    }

    /// `⏎` on the last line: the command runs with the form's words.
    fn send_form(&mut self, mut form: Form) -> Vec<Effect> {
        form.refused = None;
        if let Some((at, why)) = form.lacks(self) {
            form.at = form.line_of(self, at);
            form.refused = Some(why.into());
            self.dialog = Some(Dialog::Form(form));
            return Vec::new();
        }
        let words = form.words();
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        let said = self.entries().len();
        let effects = form.command.run_with(self, &words);
        // It may have asked something itself, as `/remove-channel` does.
        if self.dialog.is_some() {
            return effects.unwrap_or_default();
        }
        match effects.as_deref() {
            None => form.refused = Some(format!("usage: {}", form.command.usage())),
            Some([]) => match self.unsaid(said) {
                Some(why) => form.refused = Some(why),
                None => return Vec::new(),
            },
            Some([Effect::Request(request)]) if says_what_came(request) => {
                form.stage = Stage::Sent(Box::new(request.clone()));
                let request = Effect::Request(Request::Filled(Box::new(request.clone())));
                self.dialog = Some(Dialog::Form(form));
                return vec![request];
            }
            Some(_) => return effects.unwrap_or_default(),
        }
        self.dialog = Some(Dialog::Form(form));
        Vec::new()
    }

    /// forged answered what a form sent. Done, the form closes; refused, it
    /// says why. One you've closed meanwhile says it in the chat.
    pub(in crate::tui) fn form_answered(&mut self, answer: Answered) -> Vec<Effect> {
        let Answered {
            request,
            msg,
            refused,
        } = answer;
        let waits = match &mut self.dialog {
            Some(Dialog::Form(form)) if form.stage == Stage::Sent(Box::new(request)) => Some(form),
            _ => None,
        };
        match (waits, refused) {
            (None, _) => self.update(msg),
            (Some(_), None) => {
                self.dialog = None;
                self.update(msg)
            }
            (Some(form), Some(why)) => {
                form.stage = Stage::Asking;
                form.refused = Some(why);
                // The board has to know too; a note would only repeat it.
                match msg {
                    Msg::Board(_) => self.update(msg),
                    _ => Vec::new(),
                }
            }
        }
    }
}

/// Whether what comes of `request` is only said, so the form waits to say
/// it. The others open what they're about, which says it there.
fn says_what_came(request: &Request) -> bool {
    matches!(
        request,
        Request::NewChannel { .. }
            | Request::ChangeChannel { .. }
            | Request::LinkProject(_)
            | Request::Cancel(_)
            | Request::Board(_)
    )
}

#[cfg(test)]
pub(crate) mod tests;
