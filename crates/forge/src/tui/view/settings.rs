//! The Settings screen (spec §17.2), part by part, all laid out one way:
//! a part's heading, a plain sentence saying what it is and, when it isn't
//! changed here, where it is; then its rows, each a name at the text edge
//! and a value in the one column the whole page shares; then what's said
//! of the selected line. This Mac's display is drawn here; the factory's
//! parts in `factory`, and the secrets and servers in `view::secrets`. A
//! row the keys can't stop on is drawn the same, without the mark. The
//! screen scrolls to keep the selected line and what's said of it in view,
//! so that moving through the lines shows the text between them too, and
//! on the last line to the page's end.

mod factory;
#[cfg(test)]
pub(super) mod tests;

use super::rows::{Row, paint_targets};
use super::text::wrap;
use super::{PICKED, Theme};
use crate::tui::app::{App, Screen};
use crate::tui::panes::{LIST_FROM, LIST_MIN, widest};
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
    let (page, top) = shown(app, t, size(area));
    paint_targets(frame, &app.spots, area, &page.rows[top..]);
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
    /// Up from the first line, with the page's top shown: the header.
    Out,
    /// The page's end is shown, and no line follows.
    Stay,
}

/// What `↓` (`down`) or `↑` does with the Settings screen in the body
/// `area`. Down, it reads on by a screen less 2 rows while the next line's
/// view would skip rows below this view, or after the last line until the
/// page's end shows; it reads on too while the selected line is below the
/// view. Up mirrors it: it reads back while the selected line is above the
/// view, or while the line before's view would skip rows above this one,
/// or from the first line until the page's top shows. Else it moves.
pub fn walk(app: &App, area: Rect, down: bool) -> Walk {
    let t = Theme::plain();
    let (width, height) = size(area);
    let (page, top) = shown(app, &t, (width, height));
    let Some(Range { start, .. }) = page.picked else {
        return if down { Walk::Stay } else { Walk::Out };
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
        let unread = match next {
            _ if start >= top + height => true,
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
        (false, None) => Walk::Out,
    }
}

/// The page's row on top that leaves `line`, clicked on row `y` of the
/// screen, under the pointer, or as near it as shows what's said of it.
pub fn top_for(app: &App, area: Rect, line: &Line, y: u16) -> usize {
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
    let (_, height) = size(area);
    let (page, top) = shown(app, &Theme::plain(), size(area));
    page.picked
        .is_some_and(|rows| (top..top + height).contains(&rows.start))
}

/// Whether every row of the selected line is on screen in the body
/// `area`; what's said of it under its part doesn't count.
pub fn picked_whole(app: &App, area: Rect) -> bool {
    let (_, height) = size(area);
    let (page, top) = shown(app, &Theme::plain(), size(area));
    page.picked
        .is_some_and(|rows| top <= rows.start && rows.end <= top + height)
}

/// The whole screen at `width`, with `line` selected.
fn page(app: &App, t: &Theme, line: &Line, width: usize) -> Page {
    let mut page = Page::new(width, line.clone());
    mac(&mut page, app, t, line);
    factory::projects(&mut page, app, t);
    factory::routines(&mut page, app, t, line);
    super::secrets::secrets(&mut page, app, t, line);
    super::secrets::servers(&mut page, app, t, line);
    factory::files(&mut page, app, t);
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
    let last = page.lines.last().is_some_and(|last| *last == start);
    let end = if last { page.rows.len() } else { end };
    let top = end.saturating_sub(height).min(start);
    (page, top)
}

/// A value, or one paragraph of it, in its style.
pub(super) type Value = (String, Style);

/// The screen's rows as its parts add them, and which of them hold the
/// selected line and what's said of it.
pub(super) struct Page {
    /// The line selected.
    on: Line,
    rows: Vec<Row>,
    width: usize,
    /// The first row of each line the keys can be on, from the top.
    lines: Vec<usize>,
    /// The selected line's own rows.
    picked: Option<Range<usize>>,
    /// The rows of what's said of the selected line, its blank row first.
    help: Option<Range<usize>>,
}

impl Page {
    fn new(width: usize, on: Line) -> Self {
        Self {
            on,
            rows: Vec::new(),
            width,
            lines: Vec::new(),
            picked: None,
            help: None,
        }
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
        let picked = self.picked.clone()?;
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

    /// A part's heading after a blank row, under it what the part is and
    /// where it's changed, each a paragraph of its own, and a blank row.
    pub(super) fn heading(&mut self, t: &Theme, title: &str, about: &[&str]) {
        self.rows.push(Row::blank());
        self.rows.push(Row::text(EDGE, title, t.strong));
        for said in about {
            self.say(said, t.muted);
        }
        self.rows.push(Row::blank());
    }

    /// A line the keys can be on: `name` and its `value`; the selected one
    /// is lit across the page and starts the rows to show.
    pub(super) fn line(&mut self, t: &Theme, line: &Line, name: &str, value: &[Value]) {
        let at = self.rows.len();
        self.lines.push(at);
        let picked = *line == self.on;
        let rows = self.laid(t, name, value, picked).into_iter();
        let rows = rows.map(|row| row.on(Listed::Setting(line.clone())));
        if picked {
            let across = u16::try_from(self.width).unwrap_or(u16::MAX);
            let lit = |row: Row| row.fill(0, across, t.picked);
            self.rows.extend(rows.map(lit));
            self.picked = Some(at..self.rows.len());
        } else {
            self.rows.extend(rows);
        }
    }

    /// A row Settings can't change: `name` and its `value`, never marked.
    pub(super) fn fixed(&mut self, t: &Theme, name: &str, value: &[Value]) {
        let rows = self.laid(t, name, value, false);
        self.rows.extend(rows);
    }

    /// `name` at the text edge, after the mark if it's `picked`, and each
    /// paragraph of `value` wrapped in the value column: beside the name
    /// if it fits there, else under it. Nothing is cut.
    fn laid(&self, t: &Theme, name: &str, value: &[Value], picked: bool) -> Vec<Row> {
        let room = self.text_width().saturating_sub(VALUE).max(1);
        // a value that fits keeps its spaces: the closed arrow of the list's width.
        let fitted = |text: &str| {
            let text = clean(text);
            if wide(&text) <= room && !text.contains('\n') {
                vec![text]
            } else {
                wrap(&text, room)
            }
        };
        let mut values = value
            .iter()
            .filter(|(text, _)| !text.is_empty())
            .flat_map(|(text, style)| fitted(text).into_iter().map(|l| (l, *style)));
        let style = if picked { t.strong } else { t.text };
        let name = clean(name);
        let beside = wide(&name) <= NAME;
        let names = if beside {
            vec![name]
        } else {
            wrap(&name, self.text_width())
        };
        let mut rows = Vec::new();
        for (n, name) in names.into_iter().enumerate() {
            let gap = VALUE - wide(&name).min(VALUE);
            let mut spans = vec![Span::styled(name, style)];
            if let Some((text, style)) = beside.then(|| values.next()).flatten() {
                spans.push(Span::raw(" ".repeat(gap)));
                spans.push(Span::styled(text, style));
            }
            let row = Row::new(EDGE, spans);
            rows.push(if picked && n == 0 {
                row.marked(PICKED, t.accent)
            } else {
                row
            });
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

/// This Mac's part: how Forge looks and works here.
fn mac(page: &mut Page, app: &App, t: &Theme, line: &Line) {
    let mut about = vec![
        "How Forge looks and works on this Mac, kept for next time and never shared with \
         your team."
            .to_string(),
    ];
    if app.settings.no_color {
        about.push("Colors stay off: NO_COLOR is set where Forge started.".into());
    }
    if app.details.shows(Screen::Settings)
        && let Some(file) = &app.settings.file
    {
        about.push(format!("kept in {}", file.display()));
    }
    let about: Vec<&str> = about.iter().map(String::as_str).collect();
    page.heading(t, "This Mac", &about);
    for setting in Setting::ALL {
        let value = [value(app, t, setting)];
        if app.changeable(setting) {
            page.line(t, &Line::Mac(setting), &name(setting), &value);
        } else {
            page.fixed(t, &name(setting), &value);
        }
    }
    if let Line::Mac(setting) = line {
        let rows = help(app, *setting)
            .iter()
            .flat_map(|said| page.said(said, t.muted))
            .collect();
        page.under(rows);
    }
}

fn name(setting: Setting) -> String {
    match setting {
        Setting::Details(screen) => format!("details on {}", place(screen)),
        Setting::Colors => "colors".into(),
        Setting::Mouse => "the mouse".into(),
        Setting::Prompt => "the prompt".into(),
        Setting::ListWidth => "the list's width".into(),
    }
}

/// A screen as a setting's name says it.
fn place(screen: Screen) -> &'static str {
    match screen {
        Screen::Chat => "the chat",
        Screen::Board => "the board",
        Screen::Projects => "projects",
        Screen::Memory => "a bot's memory",
        Screen::Factory => "the factory",
        Screen::Files | Screen::Settings | Screen::Waiting => screen.name(),
    }
}

/// What a setting is now, in words: while the list's width is being
/// changed, between the arrows that can still change it, in the accent.
fn value(app: &App, t: &Theme, setting: Setting) -> Value {
    let on_off = |on: bool| if on { "on" } else { "off" }.to_string();
    let text = match setting {
        Setting::Details(screen) => on_off(app.details.shows(screen)),
        Setting::Colors if app.settings.no_color => "off while NO_COLOR is set".into(),
        Setting::Colors => on_off(app.settings.colors),
        Setting::Mouse if app.mouse_captured => "Forge takes it".into(),
        Setting::Mouse => "the terminal has it".into(),
        Setting::Prompt if app.prompt_off => "hidden until you write".into(),
        Setting::Prompt => "shown".into(),
        Setting::ListWidth if !app.changeable(setting) => {
            format!("hidden under {LIST_FROM} columns")
        }
        Setting::ListWidth => match (app.resizing(), app.panes.wanted) {
            (Some(width), _) => {
                let narrower = if width > LIST_MIN { "‹" } else { " " };
                let wider = if width < widest(app.panes.width) {
                    "›"
                } else {
                    " "
                };
                return (format!("{narrower} {width} columns {wider}"), t.accent);
            }
            (None, Some(_)) => format!("{} columns, as you set it", app.panes.list()),
            (None, None) => format!("{} columns, by the terminal's width", app.panes.list()),
        },
    };
    (text, t.text)
}

/// What the selected setting is and does, a paragraph each.
fn help(app: &App, setting: Setting) -> Vec<String> {
    let said: &[&str] = match setting {
        Setting::Details(_) => &[
            "Details are each step, run and step numbers, ids, paths and tokens.",
            "v shows or hides them on their own screen too.",
        ],
        Setting::Colors => {
            &["Off, the screen has no color at all; a status still has its glyph and its word."]
        }
        Setting::Mouse => &[
            "Taken, the wheel scrolls and you drag the edge of a project's list.",
            "Given back, a drag selects text. /mouse switches it too.",
        ],
        Setting::Prompt => &[
            "At the foot of every screen, to ask a bot from there. Hidden, tab still writes in it.",
            "⇧tab hides and shows it too.",
        ],
        Setting::ListWidth => {
            if let Some(width) = app.resizing() {
                let chat = app.panes.width.saturating_sub(width + 1);
                let widest = widest(app.panes.width);
                return vec![format!(
                    "The right side keeps {chat} columns in this terminal; {LIST_MIN} to \
                     {widest} fit here."
                )];
            }
            return vec![
                format!(
                    "A project's cards, beside its chat; under {LIST_FROM} columns one of \
                     the two shows."
                ),
                "Dragging its edge changes it too.".into(),
            ];
        }
    };
    said.iter().map(ToString::to_string).collect()
}
