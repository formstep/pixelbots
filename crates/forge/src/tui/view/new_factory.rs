//! What Forge asks where there's no factory yet (spec §13.1), in the whole
//! of the chat's place: with no factory there are no channels or bots to
//! show beside it. Two fields like the composer's, the one you're in with
//! your bar, and why forged wouldn't make it.

use super::rows::{Row, paint};
use super::text::wrap;
use super::words::{HANG, MINE, bar};
use super::{MARGIN, Theme};
use crate::tui::app::{App, Focus};
use crate::tui::composer::{Breaks, Writing};
use crate::tui::new_factory::{Field, NewFactory, Stage};
use forge::text::{clean, one_line};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::Span;

/// The widest its text and its fields run.
const WIDE: u16 = 76;

/// The page's rows, and where in them the cursor is: its column and row.
struct Page<'a> {
    t: &'a Theme,
    width: usize,
    /// Blank rows between its parts, where they all fit.
    gap: usize,
    rows: Vec<Row>,
    cursor: Option<(usize, usize)>,
}

impl Page<'_> {
    fn say(&mut self, text: &str, style: Style) {
        let lines = wrap(text, self.width).into_iter();
        self.rows.extend(lines.map(|l| Row::text(0, l, style)));
    }

    fn gap(&mut self) {
        self.rows.extend((0..self.gap).map(|_| Row::blank()));
    }

    /// What it asks, why, and the folder you write: with the accent's bar
    /// and the cursor while the keys are in it.
    fn field(&mut self, [asks, why]: [&str; 2], writing: &Writing, keys: Keys, empty: &str) {
        let t = self.t;
        self.gap();
        self.say(asks, t.strong);
        self.say(why, t.muted);
        let hang = usize::from(HANG);
        // One column is left at the end for the cursor.
        let laid = writing.rows(self.width.saturating_sub(hang + 1).max(1), Breaks::Marked);
        if keys == Keys::Here {
            let (row, column) = writing.place(&laid);
            self.cursor = Some((hang + column, self.rows.len() + row));
        }
        let yours = match keys {
            Keys::Here => t.accent,
            Keys::Elsewhere => t.muted,
        };
        let width = u16::try_from(self.width).unwrap_or(u16::MAX);
        for bytes in laid {
            let written = match writing.text() {
                "" => Span::styled(empty.to_string(), t.muted),
                text => Span::styled(one_line(&text[bytes]), t.text),
            };
            let spans = [bar(MINE, yours).to_vec(), vec![written]].concat();
            self.rows.push(Row::new(0, spans).fill(0, width, t.panel));
        }
    }
}

/// Whether the keys write in a field.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Keys {
    Here,
    Elsewhere,
}

fn page<'a>(app: &App, form: &NewFactory, t: &'a Theme, width: usize, gap: usize) -> Page<'a> {
    let mut page = Page {
        t,
        width,
        gap,
        rows: Vec::new(),
        cursor: None,
    };
    let keys = |field| {
        let asking = form.stage == Stage::Asking && app.focus == Focus::Typing;
        if asking && form.field == field {
            Keys::Here
        } else {
            Keys::Elsewhere
        }
    };
    page.say("Welcome to Forge", t.strong);
    page.say(
        "A team of AI bots that builds, tests, reviews and repairs your software.",
        t.muted,
    );
    page.field(
        [
            "Which code will they work on?",
            "Your project's folder. Forge changes nothing there until you ask.",
        ],
        &form.project,
        keys(Field::Project),
        "leave it empty to choose later",
    );
    page.field(
        [
            "Where does your factory go?",
            "A new folder that says who your bots are and what they may do. It's kept apart \
             from your code, so you can share it with your team.",
        ],
        &form.factory,
        keys(Field::Factory),
        "a new folder, e.g. ~/factories/shop",
    );
    match (&form.refused, form.stage) {
        (Some(why), _) => {
            page.gap();
            page.say(&clean(why), t.bad);
        }
        (None, Stage::Asking) => {}
        (None, Stage::Making | Stage::Made) => {
            page.gap();
            page.say("Making it…", t.muted);
        }
    }
    page
}

pub(super) fn new_factory(
    frame: &mut Frame<'_>,
    app: &App,
    form: &NewFactory,
    t: &Theme,
    area: Rect,
) {
    let top = u16::from(area.height >= super::ROOMY);
    let inner = Rect {
        x: area.x + MARGIN.min(area.width),
        y: area.y + top,
        width: area.width.saturating_sub(MARGIN * 2).min(WIDE),
        height: area.height.saturating_sub(top),
    };
    let width = usize::from(inner.width).max(1);
    let fits = |page: &Page<'_>| page.rows.len() <= usize::from(inner.height);
    let roomy = page(app, form, t, width, 1);
    let page = if fits(&roomy) {
        roomy
    } else {
        page(app, form, t, width, 0)
    };
    // Too short for all of it, the end shows: the fields and what's wrong.
    let above = page.rows.len().saturating_sub(usize::from(inner.height));
    paint(frame, inner, &page.rows[above..]);
    if let Some((column, row)) = page.cursor.filter(|(_, row)| *row >= above) {
        let at = |by: usize| u16::try_from(by).unwrap_or(u16::MAX / 2);
        frame.set_cursor_position((inner.x + at(column), inner.y + at(row - above)));
    }
}
