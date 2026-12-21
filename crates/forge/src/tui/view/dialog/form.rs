//! A command's form in its box (`tui::dialog::form`): what the command
//! does, a field or a list for each thing it takes, and the line that does
//! it.

use super::super::field::{At, Keys, field};
use super::super::rows::Row;
use super::super::text::{tail_cut, wrap};
use super::super::{PICKED, Theme};
use super::{Boxed, PAD};
use crate::tui::app::App;
use crate::tui::commands::{Command, Takes};
use crate::tui::completion::Item;
use crate::tui::dialog::form::{Field, Filled, Form, Line, Stage, offered};
use crate::tui::spots::Target;
use forge::columns::wide;
use forge::text::clean;
use ratatui::text::Span;

/// The columns a choice's name gets before what it is.
const NAME: usize = 16;

/// The form's rows in a box with `width` columns between its margins, and
/// the ones to keep in view.
pub(super) fn form(app: &App, form: &Form, t: &Theme, width: usize) -> Boxed {
    let mut page = Page {
        app,
        form,
        t,
        width,
        boxed: Boxed::default(),
    };
    page.rows([Row::text(PAD, title(form.command.name), t.strong)]);
    page.say(&about(form.command), t.muted);
    for (at, field) in form.fields.iter().enumerate() {
        page.field(at, field);
    }
    page.rows([Row::blank()]);
    page.send();
    page.boxed
}

/// `new-channel` as the title of its form: `New channel`.
fn title(command: &str) -> String {
    let words = command.replace('-', " ");
    let first = words.chars().take(1).flat_map(char::to_uppercase);
    first.chain(words.chars().skip(1)).collect()
}

/// What it does; for one that's shown by example, the example.
fn about(command: &Command) -> String {
    match command.about.strip_prefix("e.g. ") {
        Some(words) => format!("in one line: /{} {words}", command.name),
        None => command.about.to_string(),
    }
}

struct Page<'a> {
    app: &'a App,
    form: &'a Form,
    t: &'a Theme,
    width: usize,
    boxed: Boxed,
}

impl Page<'_> {
    fn rows(&mut self, rows: impl IntoIterator<Item = Row>) {
        self.boxed.rows.extend(rows);
    }

    fn say(&mut self, text: &str, style: ratatui::style::Style) {
        let lines = wrap(&clean(text), self.width).into_iter();
        self.rows(lines.map(|line| Row::text(PAD, line, style)));
    }

    /// The field `at`: its name, then where you write or what it offers.
    fn field(&mut self, at: usize, field: &Field) {
        self.rows([Row::blank()]);
        let from = self.boxed.rows.len();
        self.rows([Row::text(PAD, field.name, self.t.strong)]);
        match &field.filled {
            Filled::Written(writing) => {
                let here = self.form.at == Line::Field(at) && self.form.stage == Stage::Asking;
                let keys = if here { Keys::Here } else { Keys::Elsewhere };
                let such_as = match field.takes {
                    Takes::Word(text) | Takes::Text(text) | Takes::Purpose(text) => text,
                    Takes::One | Takes::Several | Takes::Written => "",
                };
                let (rows, cursor) = self::field(writing, such_as, keys, self.width, self.t);
                if here {
                    self.boxed.cursor = Some(At {
                        column: cursor.column + usize::from(PAD),
                        row: cursor.row + self.boxed.rows.len(),
                    });
                }
                let set_in = || [Span::raw(" ".repeat(PAD.into())), Span::raw("")];
                let target = || Target::Form(Line::Field(at));
                let rows = rows.into_iter();
                self.rows(rows.map(|row| row.after(set_in()).on(target())));
                self.met(&Line::Field(at), from);
            }
            Filled::Picked(_) => {
                for item in self.form.offers(self.app, at) {
                    let line = Line::Choice(at, offered(&item).to_string());
                    // The list's name shows with its first line.
                    let first = self.boxed.rows.len() == from + 1;
                    let from = if first { from } else { self.boxed.rows.len() };
                    self.choice(&line, field, &item);
                    self.met(&line, from);
                }
            }
        }
    }

    /// A word to pick: whether it is, and what it is.
    fn choice(&mut self, line: &Line, field: &Field, item: &Item) {
        let t = self.t;
        let picked = field.has(offered(item));
        let tick = match (field.takes, picked) {
            (Takes::One, true) => "(x) ",
            (Takes::One, false) => "( ) ",
            (_, true) => "[x] ",
            (_, false) => "[ ] ",
        };
        let name = clean(&item.label);
        let gap = NAME.saturating_sub(wide(&name)).max(2);
        let room = self.width.saturating_sub(wide(tick) + wide(&name) + gap);
        let spans = vec![
            Span::styled(tick, if picked { t.accent } else { t.muted }),
            Span::styled(tail_cut(&name, self.width), t.text),
            Span::raw(" ".repeat(gap)),
            Span::styled(tail_cut(&clean(&item.about), room), t.muted),
        ];
        self.line(line, spans);
    }

    /// The last line, which does it.
    fn send(&mut self) {
        let t = self.t;
        let from = self.boxed.rows.len();
        match self.form.stage {
            Stage::Asking => self.line(&Line::Send, vec![Span::styled("do it", t.strong)]),
            Stage::Sent(_) => self.say("sent; waiting for Forge…", t.muted),
        }
        self.met(&Line::Send, from);
    }

    /// A line the keys can be on, lit while they are.
    fn line(&mut self, line: &Line, spans: Vec<Span<'static>>) {
        let mut row = Row::new(PAD, spans).on(Target::Form(line.clone()));
        if self.form.at == *line && self.form.stage == Stage::Asking {
            let across = u16::try_from(self.width).unwrap_or(u16::MAX);
            row = row.marked(PICKED, self.t.accent).fill(
                0,
                across.saturating_add(PAD * 2),
                self.t.picked,
            );
        }
        self.rows([row]);
    }

    /// `line` was drawn, from row `from` on. With the keys on it, it stays
    /// in view, and why the form wasn't sent is said under it.
    fn met(&mut self, line: &Line, from: usize) {
        if self.form.at != *line {
            return;
        }
        if let Some(why) = &self.form.refused {
            self.say(why, self.t.bad);
        }
        self.boxed.keep = from..self.boxed.rows.len();
    }
}
