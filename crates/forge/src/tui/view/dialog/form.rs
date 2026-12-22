//! A command's form in its box (`tui::dialog::form`): what comes of it, a
//! field or a list for each thing it takes, and the line that says what
//! it's about to do, which is always in view.

use super::super::avatar;
use super::super::field::{self, At, Keys};
use super::super::rows::Row;
use super::super::text::{tail_cut, wrap};
use super::super::{PICKED, Theme};
use super::{Boxed, PAD};
use crate::tui::app::App;
use crate::tui::commands::Takes;
use crate::tui::completion::{Item, Kind};
use crate::tui::dialog::form::{Field, Filled, Form, Last, Line, Refused, Stage, offered};
use crate::tui::spots::{List, Target};
use forge::columns::wide;
use forge::text::clean;
use ratatui::style::Style;
use ratatui::text::Span;

/// The most rows a list gets.
const MOST: usize = 12;
/// The rows a list keeps before the blank ones between the parts go.
const SOME: usize = 5;
/// The least rows a list gets: two choices, and how many more there are.
const LEAST: usize = 3;
/// The most rows of what you write in a field that show, and the most
/// where there's no room for those.
const LINES: usize = 4;
const FEW: usize = 2;
/// The columns of the parts' names where they stand beside them.
const NAMES: usize = 12;
/// The most rows out of view that are counted.
const COUNTED: usize = 99;
/// The rows kept free for why it's refused, so that it stays where it is.
const WHY: usize = 2;
/// The columns before the words of the last line, where its `⏎` is.
const HUNG: usize = 3;

/// The form in a box with room for `width` columns and `room` rows.
pub(super) fn form(app: &App, form: &Form, t: &Theme, [width, room]: [usize; 2]) -> Boxed {
    let page = Page {
        app,
        form,
        t,
        width,
        names: names(form),
    };
    let why = page.why();
    let mut boxed = Boxed {
        head: page.head(),
        grows: WHY.saturating_sub(why.len()),
        foot: page.foot().into_iter().chain(why).collect(),
        ..Boxed::default()
    };
    let room = room.saturating_sub(boxed.head.len() + boxed.foot.len());
    let fields = form.fields.iter().enumerate();
    let parts: Vec<Part> = fields.map(|(at, field)| page.part(at, field)).collect();
    let holds = |lines| parts.iter().map(|part| part.holds(lines)).sum::<usize>();
    let wants: Vec<usize> = parts.iter().map(Part::wants).collect();
    if form.has_names_beside() {
        let all: usize = wants.iter().sum();
        let lines = lines(|lines| holds(lines) + all <= room);
        // It goes before any row of a field does.
        if holds(LINES) + all < room {
            boxed.rows.push(Row::blank());
        }
        for (at, part) in parts.into_iter().enumerate() {
            let rows = wants[at];
            page.put(&mut boxed, at, part, [lines, rows]);
        }
    } else {
        // Each has its name above it.
        let names = parts.len();
        let lists = least(&wants, LEAST);
        let lines = lines(|lines| names + holds(lines) + lists <= room);
        let left = room.saturating_sub(names + holds(lines));
        let fit = if lines == LINES {
            Fit::of(&wants, left)
        } else {
            Fit::close(&wants, left)
        };
        for ((at, part), rows) in parts.into_iter().enumerate().zip(fit.lists) {
            if fit.apart {
                boxed.rows.push(Row::blank());
            }
            page.put(&mut boxed, at, part, [lines, rows]);
        }
    }
    if form.at == Line::Send {
        boxed.keep = boxed.rows.len()..boxed.rows.len();
    }
    boxed
}

/// The columns of the parts' names, where they stand beside them.
fn names(form: &Form) -> usize {
    if form.has_names_beside() { NAMES } else { 0 }
}

/// The columns a field's text has in a box with room for `width`.
pub(super) fn field_width(form: &Form, width: usize) -> usize {
    field::room(width.saturating_sub(names(form)))
}

/// The most rows of a field that show: fewer where they don't all `fit`.
fn lines(fit: impl Fn(usize) -> bool) -> usize {
    if fit(LINES) { LINES } else { FEW }
}

/// A part, without its name.
enum Part {
    /// The rows of what you write, and the cursor in them.
    Written(Vec<Row>, At),
    /// What there is to pick from.
    Offers(Vec<Item>),
}

impl Part {
    /// The rows of a field of which at most `lines` show.
    fn holds(&self, lines: usize) -> usize {
        match self {
            Self::Written(rows, _) => rows.len().min(lines),
            Self::Offers(_) => 0,
        }
    }

    /// The rows its list would take.
    fn wants(&self) -> usize {
        match self {
            Self::Written(..) => 0,
            Self::Offers(offers) => offers.len().min(MOST),
        }
    }
}

/// How the parts share the rows there are.
struct Fit {
    /// The rows of each one's list.
    lists: Vec<usize>,
    /// Whether a blank row stands above each.
    apart: bool,
}

impl Fit {
    /// Lists that want `wants` rows in `room` of them: they shrink first,
    /// then the blank rows go, then the lists shrink on.
    fn of(wants: &[usize], room: usize) -> Self {
        let blank = wants.len();
        if least(wants, SOME) + blank > room {
            return Self::close(wants, room);
        }
        Self {
            apart: true,
            ..Self::close(wants, room - blank)
        }
    }

    /// The same without blank rows.
    fn close(wants: &[usize], room: usize) -> Self {
        Self {
            lists: share(wants, room.max(least(wants, LEAST))),
            apart: false,
        }
    }
}

/// The rows of lists that want `wants`, each with at most `rows`.
fn least(wants: &[usize], rows: usize) -> usize {
    wants.iter().map(|want| (*want).min(rows)).sum()
}

/// `room` rows shared evenly among lists that want `wants`: one that needs
/// fewer leaves the rest to the others, and an odd one goes to the first.
fn share(wants: &[usize], room: usize) -> Vec<usize> {
    let mut lists = vec![0; wants.len()];
    let mut left = room.min(wants.iter().sum());
    while left > 0 {
        for (rows, want) in lists.iter_mut().zip(wants) {
            if left > 0 && *rows < *want {
                *rows += 1;
                left -= 1;
            }
        }
    }
    lists
}

struct Page<'a> {
    app: &'a App,
    form: &'a Form,
    t: &'a Theme,
    width: usize,
    /// The columns of the parts' names; 0 where they stand above.
    names: usize,
}

impl Page<'_> {
    /// Whether the keys are on `line`.
    fn on(&self, line: &Line) -> bool {
        self.form.at == *line && self.form.stage == Stage::Asking
    }

    fn say(&self, text: &str, style: Style) -> impl Iterator<Item = Row> + use<> {
        let lines = wrap(&clean(text), self.width).into_iter();
        lines.map(move |line| Row::text(PAD, line, style))
    }

    /// The title, and what comes of it. A card it's about is on the title's
    /// row, cut if it's long.
    fn head(&self) -> Vec<Row> {
        let head = self.form.head(self.app);
        let mut rows: Vec<Row> = match head.about {
            None => self.say(&head.title, self.t.strong).collect(),
            Some(about) => {
                let room = self.width.saturating_sub(wide(&head.title) + 3);
                let about = format!(" “{}”", tail_cut(&clean(&about), room));
                let title = Span::styled(head.title, self.t.strong);
                vec![Row::new(PAD, vec![title, Span::styled(about, self.t.text)])]
            }
        };
        if !head.under.is_empty() {
            rows.extend(self.say(&head.under, self.t.muted));
        }
        rows
    }

    /// The name of the part `at` over it, and what to know of it, or why it
    /// can't stay as it is; then which of its rows are out of view.
    fn name(&self, at: usize, cut: Option<&str>) -> Row {
        let field = &self.form.fields[at];
        let name = Span::styled(field.name, self.t.strong);
        let cut = cut.map_or(String::new(), |cut| format!(" · {cut}"));
        let room = self.width.saturating_sub(wide(field.name) + wide(&cut));
        let (beside, style) = match &self.form.refused {
            Some(Refused::Field(on, why)) if *on == at => {
                (format!("  × {}", clean(why)), self.t.bad)
            }
            _ if field.hint.is_empty() => (String::new(), self.t.muted),
            _ => (format!(" · {}", clean(&field.hint)), self.t.muted),
        };
        let beside = Span::styled(tail_cut(&beside, room), style);
        Row::new(PAD, vec![name, beside, Span::styled(cut, self.t.muted)])
    }

    /// What stands before `row` of the part `at` where the names do so: its
    /// name, and under that which of its rows are out of view.
    fn beside(&self, at: usize, row: usize, cut: Option<&str>) -> Span<'static> {
        let (text, style) = match row {
            0 => (self.form.fields[at].name, self.t.strong),
            1 => (cut.unwrap_or_default(), self.t.muted),
            _ => ("", self.t.muted),
        };
        let text = if self.names == 0 { "" } else { text };
        Span::styled(format!("{text:<width$}", width = self.names), style)
    }

    fn part(&self, at: usize, field: &Field) -> Part {
        let writing = match &field.filled {
            Filled::Written(writing) => writing,
            Filled::Picked(_) => return Part::Offers(self.form.offers(self.app, at)),
        };
        let such_as = match field.takes {
            Takes::Word(text)
            | Takes::Text(text)
            | Takes::May(text)
            | Takes::Lines(text)
            | Takes::Purpose(text) => text,
            Takes::One | Takes::Several | Takes::Written => "",
        };
        let keys = if self.on(&Line::Field(at)) {
            Keys::Here
        } else {
            Keys::Elsewhere
        };
        let width = self.width.saturating_sub(self.names);
        let (rows, cursor) = field::field(writing, such_as, keys, width, self.t);
        Part::Written(rows, cursor)
    }

    /// Put the `part` with the number `at` at the end of the box, with at
    /// most `lines` rows of a field and `rows` of a list.
    fn put(&self, boxed: &mut Boxed, at: usize, part: Part, [lines, rows]: [usize; 2]) {
        let above = self.names == 0;
        let name = boxed.rows.len();
        match part {
            Part::Written(written, cursor) => {
                let here = self.on(&Line::Field(at));
                let (written, cursor, cut) = self.window(at, written, cursor, lines);
                if above {
                    boxed.rows.push(self.name(at, cut.as_deref()));
                }
                if here {
                    let row = cursor.row + boxed.rows.len();
                    boxed.cursor = Some(At { row, ..cursor });
                    boxed.keep = name..boxed.rows.len() + written.len();
                }
                boxed.rows.extend(written);
            }
            Part::Offers(offers) => {
                if above {
                    boxed.rows.push(self.name(at, None));
                }
                let (choices, lit) = self.choices(at, &offers, rows);
                if let Some(lit) = lit {
                    let row = boxed.rows.len() + lit;
                    // The list's name shows with its first line.
                    boxed.keep = if lit == 0 { name } else { row }..row + 1;
                }
                boxed.rows.extend(choices);
            }
        }
    }

    /// The `lines` rows that show of the field `at`, where the cursor is in
    /// them, and how many are out of view. Where you don't write, it shows
    /// its start.
    fn window(
        &self,
        at: usize,
        rows: Vec<Row>,
        cursor: At,
        lines: usize,
    ) -> (Vec<Row>, At, Option<String>) {
        let here = self.on(&Line::Field(at));
        let keep = if here { cursor.row } else { 0 };
        let len = rows.len();
        let list = List::Choices(at);
        let top = self.app.spots.top(list, keep..keep + 1, len, lines);
        let below = len.saturating_sub(top + lines);
        let count = |mark, rows: usize| match rows {
            0 => None,
            1..=COUNTED => Some(format!("{mark} {rows}")),
            _ => Some(format!("{mark} {COUNTED}+")),
        };
        let cut: Vec<String> = [count("↑", top), count("↓", below)]
            .into_iter()
            .flatten()
            .collect();
        let cut = (!cut.is_empty()).then(|| cut.join(" "));
        let shown = rows.into_iter().enumerate().skip(top).take(lines);
        let shown = shown.map(|(row, written)| {
            let mark = if here && row == cursor.row {
                PICKED
            } else {
                ""
            };
            let mark = format!("{mark:<width$}", width = usize::from(PAD));
            let beside = self.beside(at, row - top, cut.as_deref());
            let set_in = [Span::styled(mark, self.t.accent), beside];
            written.after(set_in).on(Target::Form(Line::Field(at)))
        });
        let shown = shown.collect();
        let cursor = At {
            column: cursor.column + usize::from(PAD) + self.names,
            row: cursor.row.saturating_sub(top),
        };
        (shown, cursor, cut)
    }

    /// The `offers` of the part `at` that fit `room` rows, the last of
    /// which counts the others; and which row the keys are on.
    fn choices(&self, at: usize, offers: &[Item], room: usize) -> (Vec<Row>, Option<usize>) {
        let field = &self.form.fields[at];
        let len = offers.len();
        let shown = if len > room {
            room.saturating_sub(1)
        } else {
            len
        };
        let line = |item: &Item| Line::Choice(at, offered(item).to_string());
        let keys = offers.iter().position(|item| self.on(&line(item)));
        let one = field.takes == Takes::One;
        let picked = || offers.iter().position(|item| field.has(offered(item)));
        let list = List::Choices(at);
        let keep = match keys.or_else(|| picked().filter(|_| one)) {
            Some(row) => row..row + 1,
            // It stays where you left it.
            None => self.app.spots.last_top(list)..0,
        };
        let top = self.app.spots.top(list, keep, len, shown);

        let names = offers.iter().map(|item| wide(&clean(&item.label)));
        let names = names.max().unwrap_or(0);
        let sparks = offers.iter().any(|item| item.kind == Kind::Bot);
        let digit = |row: usize| self.form.has_digits().then_some(row + 1);
        let visible = offers.iter().enumerate().skip(top).take(shown);
        let mut rows: Vec<Row> = visible
            .map(|(row, item)| {
                let mut spans = vec![self.beside(at, row - top, None)];
                spans.extend(self.choice(field, item, digit(row), sparks, names));
                self.line(&line(item), spans)
            })
            .collect();
        if len > shown {
            let count = |mark, more: usize| (more > 0).then(|| format!("{mark} {more} more"));
            let counts = [count("↑", top), count("↓", len - top - shown)];
            let counts: Vec<String> = counts.into_iter().flatten().collect();
            rows.push(Row::text(PAD, counts.join(" · "), self.t.muted));
        }
        (rows, keys.map(|row| row.saturating_sub(top)))
    }

    /// A word to pick: whether it is, the digit that picks it where they do,
    /// its name in a column `names` wide, after a bot's spark in a list that
    /// has `sparks`, and what it is.
    fn choice(
        &self,
        field: &Field,
        item: &Item,
        digit: Option<usize>,
        sparks: bool,
        names: usize,
    ) -> Vec<Span<'static>> {
        let t = self.t;
        let picked = field.has(offered(item));
        let tick = match (field.takes, picked) {
            (Takes::One, true) => "(x) ",
            (Takes::One, false) => "( ) ",
            (_, true) => "[x] ",
            (_, false) => "[ ] ",
        };
        let mut spans = vec![Span::styled(tick, if picked { t.accent } else { t.muted })];
        let mut room = self.width.saturating_sub(self.names + wide(tick));
        if let Some(digit) = digit {
            // From the tenth on, there's no key for it.
            let digit = if digit < 10 {
                digit.to_string()
            } else {
                String::new()
            };
            spans.push(Span::styled(format!("{digit:<2}"), t.strong));
            room = room.saturating_sub(2);
        }
        if sparks {
            spans.push(match item.kind {
                Kind::Bot => avatar::mark(self.app, t, offered(item)),
                Kind::Word | Kind::History => Span::raw(" "),
            });
            spans.push(Span::raw(" "));
            room = room.saturating_sub(2);
        }
        let name = tail_cut(&clean(&item.label), room);
        let gap = names.saturating_sub(wide(&name)) + 2;
        let room = room.saturating_sub(wide(&name) + gap);
        spans.push(Span::styled(name, t.text));
        let about = clean(&item.about);
        if !about.is_empty() && room > 0 {
            spans.push(Span::raw(" ".repeat(gap)));
            spans.push(Span::styled(tail_cut(&about, room), t.muted));
        }
        spans
    }

    /// The last line, and a blank row above it.
    fn foot(&self) -> Vec<Row> {
        let last = self.form.last(self.app);
        let style = match last {
            Last::Does(_) => self.t.strong,
            Last::Needs(_) | Last::Same(_) | Last::Sent(_) => self.t.muted,
        };
        let enter = if self.on(&Line::Send) { "⏎" } else { "" };
        let act = self.hung(enter, self.t.accent, last.words(), style);
        let act = act.into_iter().map(|spans| self.line(&Line::Send, spans));
        [Row::blank()].into_iter().chain(act).collect()
    }

    /// Why the form is refused, under its last line; what's wrong with a
    /// part stands at its name where that's above it.
    fn why(&self) -> Vec<Row> {
        let why = match &self.form.refused {
            Some(Refused::All(why)) => why.clone(),
            Some(Refused::Field(at, why)) if self.names > 0 => {
                format!("{}: {why}", self.form.fields[*at].name)
            }
            _ => return Vec::new(),
        };
        let why = self.hung("×", self.t.bad, &why, self.t.bad);
        why.into_iter().map(|spans| Row::new(PAD, spans)).collect()
    }

    /// `words` in rows, with `mark` before the first.
    fn hung(
        &self,
        mark: &str,
        marked: Style,
        words: &str,
        style: Style,
    ) -> Vec<Vec<Span<'static>>> {
        let lines = wrap(&clean(words), self.width.saturating_sub(HUNG).max(1));
        let lines = lines.into_iter().enumerate();
        let hung = lines.map(|(i, line)| {
            let mark = if i == 0 { mark } else { "" };
            let mark = Span::styled(format!("{mark:<HUNG$}"), marked);
            vec![mark, Span::styled(line, style)]
        });
        hung.collect()
    }

    /// A row of a line the keys can be on, lit and marked while they are.
    fn line(&self, line: &Line, spans: Vec<Span<'static>>) -> Row {
        let row = Row::new(PAD, spans).on(Target::Form(line.clone()));
        if !self.on(line) {
            return row;
        }
        let across = u16::try_from(self.width).unwrap_or(u16::MAX);
        let across = across.saturating_add(PAD * 2);
        row.marked(PICKED, self.t.accent)
            .fill(0, across, self.t.picked)
    }
}

#[cfg(test)]
mod tests;
