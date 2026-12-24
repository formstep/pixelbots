//! The factory page (spec §10.4, §17.2): what goes on in the factory, and
//! the lists of bots, routines and connections that opens, each with what's
//! picked in full beside it, or in its place where the terminal is narrow.
//! The lines are `overview`'s and `setup`'s, what's picked is drawn by
//! `picked`; the runs and the log on their own pages by `runs` and `log`.

use super::avatar;
use super::chrome::place;
use super::panes::{Listing, Panes, Shown, draw_detail};
use super::reading::Reading;
use super::rows::{Row, paint_targets};
use super::runs::place as place_of;
use super::text::{cell, wrap};
use super::{MARGIN, PICKED, Theme, inside};
use crate::tui::app::{App, Connection, Part, Screen};
use crate::tui::factory::Item;
use crate::tui::spots::{List, Listed, Target};
use forge::columns::wide;
use forge::text::{clean, flowing};
use forge_proto::RunSummary;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::Span;
use std::ops::Range;

mod overview;
mod picked;
mod run;
mod setup;
mod usage;

/// The columns a line's name starts after: a bot's spark, or a mark.
const MARK: usize = avatar::WIDTH;
/// The widest a list's names' column is, and the narrowest.
const NAMES: Range<usize> = 14..24;

pub(super) fn factory(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    match app.factory.part {
        Part::Overview | Part::Bots | Part::Routines | Part::Connections => {
            list_page(frame, app, t, area);
        }
        Part::Runs => super::runs::runs(frame, app, t, area),
        Part::Log => {
            let (head, panes) = Panes::new(app, area, 1, 0);
            crumb(frame, app, t, head);
            super::log::log(frame, app, t, panes.body);
        }
    }
}

/// One of the page's lists, under the way back to the first one if it's
/// another.
fn list_page(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    let (head, panes) = panes(app, area);
    crumb(frame, app, t, head);
    let list = |width| list_in(app, t, panes, area.width, width);
    let detail = |area: Rect, shown: &Shown| {
        let size = (usize::from(area.width), usize::from(area.height));
        let whole = picked::whole(app, t, area, shown);
        whole.map_or_else(Vec::new, |w| w.rows(app.read_from(), size, t))
    };
    if panes.side_by_side() {
        panes.draw(frame, app, t, List::Factory, list, detail);
    } else if app.factory.open {
        let area = inside(panes.body);
        draw_detail(frame, app, area, &detail(area, &Shown::default()));
    } else {
        list(panes.body.width).draw(frame, app, t, List::Factory, panes.body);
    }
}

/// Where the way back goes in the page's `area`, and the list and what's
/// picked under it.
fn panes(app: &App, area: Rect) -> (Rect, Panes) {
    // The wider the terminal, the more of it the list takes, up to what
    // its lines need: what goes on is told in sentences.
    let part = app.factory.part;
    let list = if part == Part::Overview {
        (area.width / 20 * 11).clamp(60, 92)
    } else {
        (area.width / 20 * 9).clamp(60, 76)
    };
    // In a single row the picked line says more than where it is.
    let head = u16::from(part != Part::Overview && area.height > 1);
    Panes::new(app, area, head, list)
}

/// The list the page shows, `width` columns wide in a page of `page`.
fn list_in(app: &App, t: &Theme, panes: Panes, page: u16, width: u16) -> Listing {
    let gap = panes.pad > 0;
    let mut list = listing(app, t, app.factory.part, width, gap);
    if app.factory.part == Part::Overview {
        list.held.splice(0..0, named(app, t, page, gap));
    }
    list
}

/// Which rows of what's picked the page shows in its `area`; none where the
/// list stands alone, or on the runs and the log.
pub(super) fn reading(app: &App, area: Rect) -> Option<Reading> {
    if app.screen != Screen::Factory || !app.factory.part.is_list() {
        return None;
    }
    let t = Theme::plain();
    let (_, panes) = panes(app, area);
    let list = |width| list_in(app, &t, panes, area.width, width);
    let (detail, shown) = if panes.side_by_side() {
        let [beside, _, detail] = panes.areas(list);
        (detail, list(beside.width).shown(beside.height))
    } else if app.factory.open {
        (inside(panes.body), Shown::default())
    } else {
        return None;
    };
    let whole = picked::whole(app, &t, detail, &shown)?;
    Some(whole.reading(usize::from(detail.height), app.read_from()))
}

/// The factory's name over its list, a blank row under it if there's a `gap`:
/// where the header of a terminal `width` wide has no room for it.
fn named(app: &App, t: &Theme, width: u16, gap: bool) -> Vec<Row> {
    let Connection::Connected { factory, .. } = &app.connection else {
        return Vec::new();
    };
    if place(app, width).is_some() {
        return Vec::new();
    }
    let mut rows = vec![Row::text(MARGIN, clean(factory), t.strong)];
    rows.extend(gap.then(Row::blank));
    rows
}

/// `factory · runs` over a page the factory's list opens, a click on
/// `factory` going back to it, and what the log is searched for.
pub(super) fn crumb(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    let part = app.factory.part;
    let search = match part {
        Part::Overview => return,
        Part::Log => log_search(app, t),
        Part::Bots | Part::Routines | Part::Connections | Part::Runs => None,
    };
    let back = Part::Overview.name();
    let mut spans = vec![
        Span::styled(back, t.muted),
        Span::styled(" · ", t.muted),
        Span::styled(part.name(), t.strong),
    ];
    spans.extend(search.into_iter().flatten());
    let wide = u16::try_from(wide(back)).unwrap_or(u16::MAX);
    let row = Row::new(MARGIN, spans).on_part(MARGIN, wide, Listed::Part(Part::Overview));
    paint_targets(frame, &app.spots, area, &[row]);
}

/// What the log is searched for, or is being.
fn log_search(app: &App, t: &Theme) -> Option<Vec<Span<'static>>> {
    match (&app.log.typing, app.log.search.as_str()) {
        (Some(typed), _) => Some(vec![
            Span::styled("   find: ", t.muted),
            Span::styled(format!("{typed}▍"), t.text),
        ]),
        (None, "") => None,
        (None, search) => Some(vec![Span::styled(format!("   find: {search}"), t.muted)]),
    }
}

/// A line of a list, before it's laid out.
struct Line {
    item: Item,
    /// What stands before its name, up to [`MARK`] columns.
    mark: Vec<Span<'static>>,
    said: Vec<Span<'static>>,
    /// The bot whose work it tells of, which the footer then doesn't count.
    tells_of: Option<String>,
    /// The card its words begin with, whose number a click opens it from.
    card: Option<u64>,
    /// What stands under it, where its words start; on its own row if it
    /// says nothing else.
    more: Option<(String, Style)>,
}

impl Line {
    fn new(item: Item, said: Vec<Span<'static>>) -> Self {
        Self {
            item,
            mark: Vec::new(),
            said,
            tells_of: None,
            card: None,
            more: None,
        }
    }

    fn marked(self, glyph: &str, style: Style) -> Self {
        Self {
            mark: vec![Span::styled(format!(" {glyph}"), style)],
            ..self
        }
    }
}

/// A list as it's put together, `width` columns wide.
struct Lines<'a> {
    app: &'a App,
    t: &'a Theme,
    width: u16,
    /// The columns its text is set in by, on both sides.
    margin: u16,
    /// Whether a blank row stands between its parts.
    gap: bool,
    /// The columns the names take.
    names: usize,
    picked: Option<Item>,
    list: Listing,
}

impl<'a> Lines<'a> {
    /// A list that will have `items`.
    fn of(app: &'a App, t: &'a Theme, items: &[Item], width: u16, margin: u16) -> Self {
        let names = items.iter().map(|item| wide(&name(app, item)));
        let widest = names.max().unwrap_or_default() + 2;
        Self {
            app,
            t,
            width,
            margin,
            gap: false,
            names: widest.clamp(NAMES.start, NAMES.end),
            picked: None,
            list: Listing::unpicked(Vec::new()),
        }
    }

    /// The columns a line has between its margins.
    fn inner(&self) -> usize {
        usize::from(self.width.saturating_sub(self.margin * 2))
    }

    /// The columns a line has after its name.
    fn room(&self) -> usize {
        self.inner().saturating_sub(MARK + self.names)
    }

    /// The name of a part of the list. What its lines add up to isn't said
    /// beside it: they say it themselves.
    fn heading(&mut self, name: &str) {
        if self.gap && !self.list.rows.is_empty() {
            self.list.rows.push(Row::blank());
        }
        self.list
            .rows
            .push(Row::text(self.margin, name, self.t.muted));
    }

    /// Words in a part's place, where it has no line.
    fn say(&mut self, text: &str) {
        let indent = self.margin + u16::try_from(MARK).unwrap_or_default();
        let lines = wrap(text, self.inner().saturating_sub(MARK));
        let rows = lines.into_iter();
        let rows = rows.map(|l| Row::text(indent, l, self.t.muted));
        self.list.rows.extend(rows);
    }

    fn line(&mut self, line: Line) {
        let t = self.t;
        let Line {
            item,
            mut mark,
            said,
            tells_of,
            card,
            more,
        } = line;
        let mut under = more.map_or_else(Vec::new, |(text, style)| {
            let lines = wrap(&text, self.room().max(1)).into_iter();
            lines.map(|l| Span::styled(l, style)).collect()
        });
        let marked: usize = mark.iter().map(Span::width).sum();
        mark.push(Span::raw(" ".repeat(MARK.saturating_sub(marked))));
        let mut spans = mark;
        spans.push(Span::styled(
            cell(&name(self.app, &item), self.names),
            t.strong,
        ));
        if said.is_empty() && !under.is_empty() {
            spans.push(under.remove(0));
        }
        spans.extend(said);
        let mut row = Row::new(self.margin, spans);
        if let Some(bot) = tells_of {
            row = row.saying_work_of(&bot);
        }
        let words_at = u16::try_from(MARK + self.names).unwrap_or(u16::MAX);
        let words_at = self.margin.saturating_add(words_at);
        let mut own = vec![row];
        own.extend(under.into_iter().map(|l| Row::new(words_at, vec![l])));
        self.list.starts.push(self.list.rows.len());
        let on = Listed::Factory(item.clone());
        if self.picked.as_ref() == Some(&item) {
            let at = self.list.rows.len();
            self.list.picked = at..at + own.len();
            own[0] = own[0].clone().marked(PICKED, t.accent);
            let fill = |row: Row| row.fill(0, self.width, t.picked);
            own = own.into_iter().map(fill).collect();
            self.list.cut = Some(fill(Row::text(words_at, "…", t.muted)).on(on.clone()));
        }
        let at = self.list.rows.len();
        let own = own.into_iter().map(|row| row.on(on.clone()));
        self.list.rows.extend(own);
        if let Some(card) = card {
            let number = u16::try_from(format!("#{card}").len()).unwrap_or(u16::MAX);
            let first = &mut self.list.rows[at];
            *first = std::mem::take(first).on_part(words_at, number, Target::Link(card));
        }
    }
}

/// The list of `part` in a pane `width` wide, a blank row between its parts
/// if there's a `gap`, under what's about every routine, where that shows.
fn listing(app: &App, t: &Theme, part: Part, width: u16, gap: bool) -> Listing {
    let mut lines = Lines::of(app, t, &app.factory_items(), width, MARGIN);
    lines.gap = gap;
    lines.picked = app.factory_item();
    if matches!(part, Part::Overview | Part::Routines) {
        let mut held = super::routines::about_all(&app.routines, t, lines.inner());
        if gap && !held.is_empty() {
            held.push(Row::blank());
        }
        lines.list.held = held;
    }
    match part {
        Part::Overview => overview::groups(&mut lines),
        part => setup::list(&mut lines, part),
    }
    lines.list
}

/// What a line of a list is called: a run by its bot.
fn name(app: &App, item: &Item) -> String {
    match item {
        Item::Run(run) => {
            let run = app.run_numbered(*run);
            run.map(|run| clean(&run.bot)).unwrap_or_default()
        }
        Item::Bot(name) | Item::Routine(name) | Item::Connection(name) => clean(name),
        Item::Usage => "usage".into(),
        Item::Page(part) => part.name().into(),
    }
}

/// `1 bot`, `6 bots`.
fn counted(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

/// A card a run works on, by its title where that's known.
fn card(app: &App, card: u64) -> String {
    let today = app.factory.used().into_iter().flat_map(|u| &u.by_card);
    let mut used = today.filter(|used| used.card == Some(card));
    let used = used.find_map(|used| used.title.as_deref());
    let title = used.or_else(|| app.board.card(card).map(|c| c.title.as_str()));
    match title {
        Some(title) => format!("#{card} {}", flowing(title)),
        None => format!("#{card}"),
    }
}

/// What a run is for, in a few words on a line: its card, the routine that
/// started it, or what it was asked.
fn work(app: &App, run: &RunSummary) -> String {
    if let Some(number) = run.card {
        return card(app, number);
    }
    if let Some(routine) = &run.routine {
        return clean(routine);
    }
    let asked = asked_of(run);
    let first = asked.as_deref().and_then(|asked| asked.lines().next());
    first.map_or_else(|| format!("from {}", place_of(&run.channel)), flowing)
}

/// What a run was asked, without the name of the bot it was asked of.
fn asked_of(run: &RunSummary) -> Option<String> {
    let asked = clean(run.asked.as_deref()?);
    let named = asked.trim_start().strip_prefix(&format!("@{}", run.bot));
    let named = named.filter(|rest| rest.starts_with(char::is_whitespace));
    Some(named.unwrap_or(&asked).trim().into()).filter(|asked: &String| !asked.is_empty())
}

#[cfg(test)]
pub(in crate::tui) mod tests;
