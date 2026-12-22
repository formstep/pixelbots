//! A command's form in its box (`tui::dialog::form`): what comes of it, a
//! field or a list for each thing it takes, and the line that says what
//! it's about to do, which is always in view.

use super::super::avatar;
use super::super::field::{At, Keys, field};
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
/// The most rows of what you write in a field that show.
const LINES: usize = 4;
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
    };
    let why = page.why();
    let mut boxed = Boxed {
        head: page.head(),
        grows: WHY.saturating_sub(why.len()),
        foot: page.foot().into_iter().chain(why).collect(),
        ..Boxed::default()
    };
    let fields = form.fields.iter().enumerate();
    let parts: Vec<Part> = fields.map(|(at, field)| page.part(at, field)).collect();
    let wants: Vec<usize> = parts.iter().map(Part::wants).collect();
    let held = boxed.head.len() + boxed.foot.len() + parts.iter().map(Part::holds).sum::<usize>();
    let fit = Fit::of(&wants, room.saturating_sub(held));
    for ((at, part), rows) in parts.into_iter().enumerate().zip(fit.lists) {
        if fit.apart {
            boxed.rows.push(Row::blank());
        }
        let name = boxed.rows.len();
        boxed.rows.push(page.name(at));
        match part {
            Part::Written(written, cursor) => {
                if page.on(&Line::Field(at)) {
                    let row = cursor.row + boxed.rows.len();
                    boxed.cursor = Some(At { row, ..cursor });
                    boxed.keep = name..boxed.rows.len() + written.len();
                }
                boxed.rows.extend(written);
            }
            Part::Offers(offers) => {
                let (choices, lit) = page.choices(at, &offers, rows);
                if let Some(lit) = lit {
                    let row = boxed.rows.len() + lit;
                    // The list's name shows with its first line.
                    boxed.keep = if lit == 0 { name } else { row }..row + 1;
                }
                boxed.rows.extend(choices);
            }
        }
    }
    if form.at == Line::Send {
        boxed.keep = boxed.rows.len()..boxed.rows.len();
    }
    boxed
}

/// What's under a part's name.
enum Part {
    /// Where you write, and the cursor in it.
    Written(Vec<Row>, At),
    /// What there is to pick from.
    Offers(Vec<Item>),
}

impl Part {
    /// The rows it has whatever the room is, its name with them.
    fn holds(&self) -> usize {
        match self {
            Self::Written(rows, _) => 1 + rows.len(),
            Self::Offers(_) => 1,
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
        let least = |rows: usize| wants.iter().map(|want| (*want).min(rows)).sum::<usize>();
        let blank = wants.len();
        let apart = least(SOME) + blank <= room;
        let room = if apart { room - blank } else { room };
        Self {
            lists: share(wants, room.max(least(LEAST))),
            apart,
        }
    }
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

    /// The name of the part `at`, and what to know of it, or why it can't
    /// stay as it is.
    fn name(&self, at: usize) -> Row {
        let field = &self.form.fields[at];
        let name = Span::styled(field.name, self.t.strong);
        let room = self.width.saturating_sub(wide(field.name));
        let (beside, style) = match &self.form.refused {
            Some(Refused::Field(on, why)) if *on == at => {
                (format!("  × {}", clean(why)), self.t.bad)
            }
            _ if field.hint.is_empty() => (String::new(), self.t.muted),
            _ => (format!(" · {}", clean(&field.hint)), self.t.muted),
        };
        let beside = Span::styled(tail_cut(&beside, room), style);
        Row::new(PAD, vec![name, beside])
    }

    fn part(&self, at: usize, field: &Field) -> Part {
        let writing = match &field.filled {
            Filled::Written(writing) => writing,
            Filled::Picked(_) => return Part::Offers(self.form.offers(self.app, at)),
        };
        let such_as = match field.takes {
            Takes::Word(text) | Takes::Text(text) | Takes::Purpose(text) => text,
            Takes::One | Takes::Several | Takes::Written => "",
        };
        let here = self.on(&Line::Field(at));
        let keys = if here { Keys::Here } else { Keys::Elsewhere };
        let (rows, cursor) = self::field(writing, such_as, keys, self.width, self.t);
        // Of a long one, the rows down to where you write.
        let above = cursor
            .row
            .saturating_sub(LINES - 1)
            .min(rows.len().saturating_sub(LINES));
        let rows = rows.into_iter().skip(above).take(LINES);
        let rows = rows.enumerate().map(|(row, written)| {
            let mark = if here && row + above == cursor.row {
                PICKED
            } else {
                ""
            };
            let mark = format!("{mark:<width$}", width = usize::from(PAD));
            let set_in = [Span::styled(mark, self.t.accent), Span::raw("")];
            written.after(set_in).on(Target::Form(Line::Field(at)))
        });
        let cursor = At {
            column: cursor.column + usize::from(PAD),
            row: cursor.row - above,
        };
        Part::Written(rows.collect(), cursor)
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
                let choice = self.choice(field, item, digit(row), sparks, names);
                self.line(&line(item), choice)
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
        let mut room = self.width.saturating_sub(wide(tick));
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

    /// Why the form is refused as a whole, under its last line.
    fn why(&self) -> Vec<Row> {
        let Some(Refused::All(why)) = &self.form.refused else {
            return Vec::new();
        };
        let why = self.hung("×", self.t.bad, why, self.t.bad);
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
