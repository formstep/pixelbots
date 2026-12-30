//! The Settings screen (spec §17.2): what you set on this Mac, and in its
//! last line where everything else is. Every part is laid out one way: its
//! heading, but for the first part, which needs none; right under it its
//! rows, each a name at the text edge and a value in the one column the
//! whole page shares; then what's said of the selected line. A part with
//! nothing in it isn't there. This Mac's display is drawn here, the models in
//! `models`, and the secrets and servers in `view::secrets`. A
//! row the keys can't stop on is drawn the same, without the mark. The
//! screen scrolls to keep the selected line and what's said of it in view,
//! so that moving through the lines shows the text between them too, and
//! on the last line to the page's end.

pub(super) mod models;
#[cfg(test)]
pub(super) mod tests;

use super::cursor::Cursor;
use super::rows::{Row, paint_targets};
use super::text::wrap;
use super::{Theme, over_page};
use crate::tui::after_limit::Switch;
use crate::tui::app::{App, Connection};
use crate::tui::at_once::Number;
use crate::tui::settings::Setting;
use crate::tui::settings::lines::Line;
use crate::tui::spots::Listed;
use forge::columns::wide;
use forge::text::clean;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::Span;
use std::ops::Range;

/// The text edge: where headings, sentences, names and what's said of a
/// line start, after the selected line's mark; as many columns stay blank
/// on the right.
pub(super) const EDGE: u16 = super::MARGIN;
/// Where values start, from the text edge.
const VALUE: usize = 28;
/// The widest name that stands beside its value; a longer one takes rows
/// of its own and its value goes under it.
const NAME: usize = VALUE - 2;
/// The widest text gets, from the text edge, however wide the screen.
const MOST: usize = 100;

pub(super) fn settings(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    if app.settings.models.form.is_some() {
        models::form::draw(frame, app, t, area);
    } else {
        let area = ground(app, area);
        let (page, top) = shown(app, t, size(area));
        paint_targets(frame, &app.spots, area, &page.rows[top..]);
    }
}

/// Where the page's rows stand in its `area`.
fn ground(app: &App, area: Rect) -> Rect {
    let over = over_page(app, area);
    Rect {
        y: area.y + over,
        height: area.height.saturating_sub(over),
        ..area
    }
}

fn size(area: Rect) -> (usize, usize) {
    (usize::from(area.width), usize::from(area.height))
}

/// The page as it's shown in a room `size` big, and its row on top: the
/// selected line's view, or where you've read on to past it.
fn shown(app: &App, t: &Theme, size: (usize, usize)) -> (Page, usize) {
    let (page, top) = scrolled(app, t, &app.settings_line(), size);
    let top = match app.settings.read {
        Some(read) => read.min(page.rows.len().saturating_sub(size.1)),
        None => top,
    };
    (page, top)
}

/// What `↓` (or `↑`) does on the Settings screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Walk {
    /// Select the next line (or the one before).
    Move,
    /// Leave the selection where it is and show the page from this row:
    /// rows no line stands on haven't been shown on the way yet.
    Read(usize),
    /// The page's end is shown, and no line follows; or its top, and none
    /// comes before.
    Stay,
}

/// What `↓` (`down`) or `↑` does with the Settings screen in the body
/// `area`. Down, it reads on by a screen less 2 rows while the next line's
/// view would skip rows below this view, while what's said of this line goes
/// on below it, or after the last line until the
/// page's end shows; it reads on too while the selected line is below the
/// view. Up mirrors it: it reads back while the selected line is above the
/// view, or while the line before's view would skip rows above this one,
/// or from the first line until the page's top shows. Else it moves.
pub fn walk(app: &App, area: Rect, down: bool) -> Walk {
    let t = Theme::plain();
    let (width, height) = size(ground(app, area));
    let (page, top) = shown(app, &t, (width, height));
    let Some(Range { start, .. }) = page.picked() else {
        return Walk::Stay;
    };
    let step = height.saturating_sub(2).max(1);
    let lines = app.settings_lines();
    let at = lines.iter().position(|l| *l == app.settings_line());
    // Where a line's view starts and ends, as rows of any line's page.
    let view_of = |line: &Line| {
        let (page, top) = scrolled(app, &t, line, (width, height));
        (page.base(top), page.base(top + height))
    };
    let (shown_top, shown_end) = (page.base(top), page.base(top + height));
    if down {
        let last_top = page.rows.len().saturating_sub(height);
        let next = at.and_then(|at| lines.get(at + 1));
        let cut = page
            .help
            .as_ref()
            .is_some_and(|help| help.end > top + height);
        let unread = match next {
            _ if start >= top + height || cut => true,
            Some(next) => view_of(next).0 > shown_end,
            None => top < last_top,
        };
        return match (unread, next) {
            (true, _) => Walk::Read((top + step).min(last_top)),
            (false, Some(_)) => Walk::Move,
            (false, None) => Walk::Stay,
        };
    }
    let before = at
        .and_then(|at| at.checked_sub(1))
        .and_then(|at| lines.get(at));
    let unread = match before {
        _ if start < top => true,
        Some(before) => view_of(before).1 < shown_top,
        None => top > 0,
    };
    match (unread, before) {
        (true, _) => Walk::Read(top.saturating_sub(step)),
        (false, Some(_)) => Walk::Move,
        (false, None) => Walk::Stay,
    }
}

/// The page's row on top that leaves `line`, clicked on row `y` of the
/// screen, under the pointer, or as near it as shows what's said of it.
pub fn top_for(app: &App, area: Rect, line: &Line, y: u16) -> usize {
    let area = ground(app, area);
    let (width, height) = size(area);
    let page = page(app, &Theme::plain(), line, width);
    let Range { start, end } = page.to_show().unwrap_or_default();
    start
        .saturating_sub(usize::from(y.saturating_sub(area.y)))
        .max(end.saturating_sub(height))
        .min(start)
}

/// Whether the selected line is on screen in the body `area`: the keys
/// act on it only then.
pub fn picked_shown(app: &App, area: Rect) -> bool {
    let size = size(ground(app, area));
    let (page, top) = shown(app, &Theme::plain(), size);
    page.picked()
        .is_some_and(|rows| (top..top + size.1).contains(&rows.start))
}

/// Whether every row of `line` is on screen in the body `area`; what's
/// said of the selected one under its part doesn't count.
pub fn whole(app: &App, area: Rect, line: &Line) -> bool {
    let size = size(ground(app, area));
    let (page, top) = shown(app, &Theme::plain(), size);
    page.rows_of(line)
        .is_some_and(|rows| top <= rows.start && rows.end <= top + size.1)
}

/// The whole screen at `width`, with `line` selected.
fn page(app: &App, t: &Theme, line: &Line, width: usize) -> Page {
    let mut page = Page::new(app, width, line.clone());
    mac(&mut page, app, t, line);
    models::rows(&mut page, app, t, line);
    super::secrets::unlisted(&mut page, app, t);
    super::secrets::secrets(&mut page, app, t, line);
    super::secrets::servers(&mut page, app, t, line);
    // Without a factory there are no files, and nobody to ask.
    if app.connection != Connection::NoFactory {
        page.rows.push(Row::blank());
        page.say(
            "Everything else is in the factory's files. Ask a bot to change it.",
            t.muted,
        );
    }
    page
}

/// The screen with `line` selected, and the row it's drawn from: the top,
/// or as far down as the line and what's said of it need to fit. No key
/// stops on what follows the last line, so its view goes on to the page's
/// end, as far as keeps the line in view.
fn scrolled(app: &App, t: &Theme, line: &Line, (width, height): (usize, usize)) -> (Page, usize) {
    let page = page(app, t, line, width);
    let Some(Range { start, end }) = page.to_show() else {
        return (page, 0);
    };
    let last = page.lines.last().is_some_and(|(last, _)| last == line);
    let end = if last { page.rows.len() } else { end };
    let top = end.saturating_sub(height);
    // A value shows where you type it, however much is said over it.
    let typing = app.secrets.entering.is_some();
    let top = if typing { top } else { top.min(start) };
    (page, top)
}

/// A value, or one paragraph of it, in its style.
pub(super) type Value = (String, Style);

/// The screen's rows as its parts add them, and which of them hold the
/// selected line and what's said of it.
pub(super) struct Page {
    /// The line selected, and how it's shown.
    on: Line,
    cursor: Cursor,
    rows: Vec<Row>,
    width: usize,
    /// Each line the keys can be on and its own rows, from the top.
    lines: Vec<(Line, Range<usize>)>,
    /// The rows of what's said of the selected line, its blank row first.
    help: Option<Range<usize>>,
}

impl Page {
    fn new(app: &App, width: usize, on: Line) -> Self {
        Self {
            on,
            cursor: Cursor::on_page(app),
            rows: Vec::new(),
            width,
            lines: Vec::new(),
            help: None,
        }
    }

    /// The rows of `line` itself, if it's on the page.
    fn rows_of(&self, line: &Line) -> Option<Range<usize>> {
        let (_, rows) = self.lines.iter().find(|(of, _)| of == line)?;
        Some(rows.clone())
    }

    /// The selected line's own rows.
    fn picked(&self) -> Option<Range<usize>> {
        self.rows_of(&self.on)
    }

    /// `row` as it stands on the page whatever line is selected: what's
    /// said of a line is left out, so the pages of two lines agree.
    fn base(&self, row: usize) -> usize {
        match &self.help {
            Some(help) if row >= help.end => row - help.len(),
            Some(help) if row >= help.start => help.start,
            _ => row,
        }
    }

    /// The rows the screen scrolls to: from the selected line's first to
    /// the last of what's said of it.
    fn to_show(&self) -> Option<Range<usize>> {
        let picked = self.picked()?;
        let end = self.help.as_ref().map_or(picked.end, |help| help.end);
        Some(picked.start..end)
    }

    /// The columns text has from the text edge.
    fn text_width(&self) -> usize {
        self.width.saturating_sub(usize::from(EDGE * 2)).min(MOST)
    }

    /// `text` wrapped from the text edge, in `style`.
    pub(super) fn said(&self, text: &str, style: Style) -> Vec<Row> {
        wrap(text, self.text_width())
            .into_iter()
            .map(|l| Row::text(EDGE, l, style))
            .collect()
    }

    /// `text` wrapped from the text edge, in `style`, on the page.
    pub(super) fn say(&mut self, text: &str, style: Style) {
        let rows = self.said(text, style);
        self.rows.extend(rows);
    }

    /// A part's heading, after a blank row that parts it from the one over
    /// it.
    pub(super) fn heading(&mut self, t: &Theme, title: &str) {
        self.rows.push(Row::blank());
        self.rows.push(Row::text(EDGE, title, t.strong));
    }

    /// A line the keys can be on: `name` and its `value`; the selected one
    /// is lit across the page and starts the rows to show.
    pub(super) fn line(&mut self, t: &Theme, line: &Line, name: &str, value: &[Value]) {
        let at = self.rows.len();
        let picked = *line == self.on;
        let rows = self.laid(t, name, value, picked).into_iter();
        let rows = rows.map(|row| row.on(Listed::Setting(line.clone())));
        if picked {
            let rows = self.on_them(t, rows.collect());
            self.rows.extend(rows);
        } else {
            self.rows.extend(rows);
        }
        self.lines.push((line.clone(), at..self.rows.len()));
    }

    /// `rows` as those of the line selected.
    fn on_them(&self, t: &Theme, rows: Vec<Row>) -> Vec<Row> {
        let across = u16::try_from(self.width).unwrap_or(u16::MAX);
        self.cursor.rows(t, rows, across)
    }

    /// What you type goes on where the last row ends.
    fn typed_in(&mut self, t: &Theme) {
        if let Some(row) = self.rows.last_mut() {
            row.line.push_span(Span::styled("▏", t.accent));
        }
    }

    /// A row Settings can't change: `name` and its `value`, never marked.
    pub(super) fn fixed(&mut self, t: &Theme, name: &str, value: &[Value]) {
        let rows = self.laid(t, name, value, false);
        self.rows.extend(rows);
    }

    /// `name` at the text edge, bold if it's `picked`, and each paragraph of
    /// `value` wrapped in the value column: beside the name if it fits there,
    /// else under it. Nothing is cut.
    fn laid(&self, t: &Theme, name: &str, value: &[Value], picked: bool) -> Vec<Row> {
        let room = self.text_width().saturating_sub(VALUE).max(1);
        let mut values = value
            .iter()
            .filter(|(text, _)| !text.is_empty())
            .flat_map(|(text, style)| wrap(&clean(text), room).into_iter().map(|l| (l, *style)));
        let style = if picked { t.strong } else { t.text };
        let name = clean(name);
        let beside = wide(&name) <= NAME;
        let names = if beside {
            vec![name]
        } else {
            wrap(&name, self.text_width())
        };
        let mut rows = Vec::new();
        for name in names {
            let gap = VALUE - wide(&name).min(VALUE);
            let mut spans = vec![Span::styled(name, style)];
            if let Some((text, style)) = beside.then(|| values.next()).flatten() {
                spans.push(Span::raw(" ".repeat(gap)));
                spans.push(Span::styled(text, style));
            }
            rows.push(Row::new(EDGE, spans));
        }
        let column = EDGE + u16::try_from(VALUE).unwrap_or(u16::MAX);
        rows.extend(values.map(|(text, style)| Row::text(column, text, style)));
        rows
    }

    /// What's said of the selected line, under its part after a blank
    /// row: the rows to show go to its end.
    pub(super) fn under(&mut self, rows: Vec<Row>) {
        if rows.is_empty() {
            return;
        }
        let first = self.rows.len();
        self.rows.push(Row::blank());
        self.rows.extend(rows);
        self.help = Some(first..self.rows.len());
    }
}

/// Why what you last asked for `line` wasn't done, under what it says now.
pub(super) fn failure(app: &App, t: &Theme, line: &Line) -> Option<Value> {
    let why = app.settings.failed(line)?;
    Some((format!("× {why}"), t.bad))
}

/// This Mac's part: how Forge looks and works here.
fn mac(page: &mut Page, app: &App, t: &Theme, line: &Line) {
    if app.settings.no_color {
        page.say(
            "Colors stay off: NO_COLOR is set where Forge started.",
            t.muted,
        );
        page.rows.push(Row::blank());
    }
    for setting in app.mac_settings() {
        let value = value(app, t, setting);
        if app.changeable(setting) {
            page.line(t, &Line::Mac(setting), name(setting), &value);
            if setting == Setting::AtOnce && app.at_once.typed().is_some() {
                page.typed_in(t);
            }
        } else {
            page.fixed(t, name(setting), &value);
        }
    }
    if let Line::Mac(setting) = line {
        page.under(page.said(help(*setting), t.muted));
    }
}

fn name(setting: Setting) -> &'static str {
    match setting {
        Setting::Colors => "colors",
        Setting::Mouse => "the mouse",
        Setting::Prompt => "the prompt",
        Setting::AfterLimit => "go on after a limit",
        Setting::AtOnce => "bots at once",
    }
}

/// How many bots work at once: the number that holds, and under it why
/// that isn't the one kept here or the one you just sent; or the number
/// you're typing alone.
fn at_once(app: &App, t: &Theme) -> Vec<Value> {
    let now = match &app.at_once.number {
        Number::Loading => return vec![("loading…".into(), t.muted)],
        Number::Failed(why) => return vec![(format!("× {why}"), t.bad)],
        Number::Known(now) => now,
    };
    if let Some(typed) = app.at_once.typed() {
        return vec![(typed.to_string(), t.text)];
    }
    let problem = now.problem.as_ref();
    let problem = problem.map(|why| (format!("× {why}"), t.bad));
    let failure = failure(app, t, &Line::Mac(Setting::AtOnce));
    let mut value = vec![(now.runs.to_string(), t.text)];
    value.extend(problem.into_iter().chain(failure));
    value
}

/// What a setting is now, in words.
fn value(app: &App, t: &Theme, setting: Setting) -> Vec<Value> {
    let on_off = |on: bool| if on { "on" } else { "off" }.to_string();
    let text = match setting {
        Setting::Colors => on_off(app.settings.colored()),
        Setting::Mouse if app.mouse_captured => "Forge takes it".into(),
        Setting::Mouse => "the terminal has it".into(),
        Setting::Prompt if app.prompt_off => "hidden until you write".into(),
        Setting::Prompt => "shown".into(),
        Setting::AfterLimit => match &app.after_limit.switch {
            Switch::Loading => return vec![("loading…".into(), t.muted)],
            Switch::Failed(why) => return vec![(format!("× {why}"), t.bad)],
            Switch::GoesOn => on_off(true),
            Switch::AsksYou => on_off(false),
        },
        Setting::AtOnce => return at_once(app, t),
    };
    vec![(text, t.text)]
}

/// What the selected setting does, in one sentence.
fn help(setting: Setting) -> &'static str {
    match setting {
        Setting::Colors => "Off, a status still has its glyph and its word.",
        Setting::Mouse => "Given to the terminal, a drag selects text.",
        Setting::Prompt => "Hidden, it's there again while you write.",
        Setting::AfterLimit => {
            "On, work that stopped at your Claude limit goes on by itself once it resets."
        }
        Setting::AtOnce => "The others wait their turn, and a lower number stops nobody at work.",
    }
}
