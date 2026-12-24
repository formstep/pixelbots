//! The factory page (spec §17.2, mockup `read-only/Factory`): one list of
//! the bots, the routines, the connections, the runs and the log, and
//! what the day used, with what's picked in full beside it, or in its place
//! where the terminal is narrow. What's picked is drawn by `picked`, and by
//! `routines` and `usage`; the runs and the log on their own pages by
//! `runs` and `log`.

use super::avatar;
use super::chrome::place;
use super::panes::{Listing, Panes, Shown, draw_detail};
use super::rows::{Row, paint_targets};
use super::text::{cell, clock, short_count, tail_cut, wrap};
use super::{MARGIN, PICKED, Theme, inside};
use crate::tui::app::{App, Connection, Part};
use crate::tui::factory::Item;
use crate::tui::spots::{List, Listed};
use forge::columns::wide;
use forge::text::clean;
use forge_proto::{BotInfo, BotStatus, McpServerInfo, RoutineSwitch, RunStatus, RunSummary};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::Span;
use std::ops::Range;

mod picked;
mod usage;

/// The columns a line's name starts after: a bot's spark, or a mark.
const MARK: usize = avatar::WIDTH;
/// The widest a list's names' column is, and the narrowest.
const NAMES: Range<usize> = 14..24;

pub(super) fn factory(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    match app.factory.part {
        Part::Overview => overview(frame, app, t, area),
        Part::Runs => super::runs::runs(frame, app, t, area),
        Part::Log => {
            let (head, panes) = Panes::new(app, area, 1, 0);
            crumb(frame, app, t, head);
            super::log::log(frame, app, t, panes.body);
        }
    }
}

fn overview(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    // The wider the terminal, the more of it the list takes, up to what
    // its lines need.
    let list = (area.width / 20 * 9).clamp(60, 76);
    let (_, panes) = Panes::new(app, area, 0, list);
    let gap = panes.pad > 0;
    if panes.side_by_side() {
        panes.draw(
            frame,
            app,
            t,
            List::Factory,
            |width| listing(app, t, width, gap),
            |area, shown| picked::rows(app, t, area, shown),
        );
    } else if app.factory.open {
        let area = inside(panes.body);
        let rows = picked::rows(app, t, area, &Shown::default());
        draw_detail(frame, app, area, &rows);
    } else {
        let mut list = listing(app, t, panes.body.width, gap);
        list.held.splice(0..0, named(app, t, area.width, gap));
        list.draw(frame, app, t, List::Factory, panes.body);
    }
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
    let (page, search) = match app.factory.part {
        Part::Overview => return,
        Part::Runs => ("runs", None),
        Part::Log => ("log", log_search(app, t)),
    };
    let back = "factory";
    let mut spans = vec![
        Span::styled(back, t.muted),
        Span::styled(" · ", t.muted),
        Span::styled(page, t.strong),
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

/// The list as it's put together, `width` columns wide.
struct Lines<'a> {
    t: &'a Theme,
    width: u16,
    /// Whether a blank row stands between its parts.
    gap: bool,
    /// The columns the names take.
    names: usize,
    picked: Item,
    list: Listing,
}

impl Lines<'_> {
    /// The columns a line has between its margins.
    fn inner(&self) -> usize {
        usize::from(self.width.saturating_sub(MARGIN * 2))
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
        self.list.rows.push(Row::text(MARGIN, name, self.t.muted));
    }

    /// Words in a part's place, where it has no line.
    fn say(&mut self, text: &str) {
        let indent = MARGIN + u16::try_from(MARK).unwrap_or_default();
        let lines = wrap(text, self.inner().saturating_sub(MARK));
        let rows = lines.into_iter();
        let rows = rows.map(|l| Row::text(indent, l, self.t.muted));
        self.list.rows.extend(rows);
    }

    /// The line of `item`: its mark, [`MARK`] columns wide, its name and
    /// what's said of it, and under it `more`, where its words start.
    fn line(
        &mut self,
        item: &Item,
        mark: Vec<Span<'static>>,
        said: Vec<Span<'static>>,
        more: &[(String, Style)],
    ) {
        let t = self.t;
        let mut spans = mark;
        let marked: usize = spans.iter().map(Span::width).sum();
        spans.push(Span::raw(" ".repeat(MARK.saturating_sub(marked))));
        spans.push(Span::styled(cell(&clean(name(item)), self.names), t.strong));
        spans.extend(said);
        let mut own = vec![Row::new(MARGIN, spans)];
        if let Item::Bot(bot) = item {
            own[0] = std::mem::take(&mut own[0]).saying_work_of(bot);
        }
        let under = u16::try_from(MARK + self.names).unwrap_or(u16::MAX);
        let under = MARGIN.saturating_add(under);
        for (text, style) in more {
            let lines = wrap(text, self.room().max(1)).into_iter();
            own.extend(lines.map(|l| Row::text(under, l, *style)));
        }
        self.list.starts.push(self.list.rows.len());
        let on = Listed::Factory(item.clone());
        if *item == self.picked {
            let at = self.list.rows.len();
            self.list.picked = at..at + own.len();
            own[0] = own[0].clone().marked(PICKED, t.accent);
            let fill = |row: Row| row.fill(0, self.width, t.picked);
            own = own.into_iter().map(fill).collect();
            self.list.cut = Some(fill(Row::text(under, "…", t.muted)).on(on.clone()));
        }
        let own = own.into_iter().map(|row| row.on(on.clone()));
        self.list.rows.extend(own);
    }
}

/// The list in a pane `width` wide, a blank row between its parts if
/// there's a `gap`, under what's about every routine, if anything is.
fn listing(app: &App, t: &Theme, width: u16, gap: bool) -> Listing {
    let names = app.factory_items();
    let names = names.iter().map(|item| wide(&clean(name(item))));
    let widest = names.max().unwrap_or_default() + 2;
    let mut lines = Lines {
        t,
        width,
        gap,
        names: widest.clamp(NAMES.start, NAMES.end),
        picked: app.factory_item(),
        list: Listing::unpicked(Vec::new()),
    };
    let inner = lines.inner();
    let mut held = super::routines::about_all(&app.routines, t, inner);
    if gap && !held.is_empty() {
        held.push(Row::blank());
    }
    lines.list.held = held;
    bots(&mut lines, app);
    routines(&mut lines, app);
    history(&mut lines, app);
    connections(&mut lines, app);
    used(&mut lines, app);
    lines.list
}

/// What a line of the list is called.
fn name(item: &Item) -> &str {
    match item {
        Item::Bot(name) | Item::Routine(name) | Item::Connection(name) => name,
        Item::Runs => "runs",
        Item::Log => "log",
        Item::Usage => "today",
    }
}

/// `1 bot`, `6 bots`.
fn counted(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

fn bots(lines: &mut Lines<'_>, app: &App) {
    lines.heading("bots");
    if app.bots.is_empty() {
        lines.say("No bots yet. Each is a folder in the factory's bots/.");
    }
    for bot in &app.bots {
        let (words, style) = doing(app, bot, lines.t);
        let said = Span::styled(tail_cut(&words, lines.room()), style);
        let mark = avatar::line(app, lines.t, &bot.id);
        lines.line(&Item::Bot(bot.id.clone()), mark, vec![said], &[]);
    }
}

/// What a bot is doing in words: nothing for an idle one, but that its last
/// run failed or that notes wait for it. What it works on, its detail says.
fn doing(app: &App, bot: &BotInfo, t: &Theme) -> (String, Style) {
    let tone = t.tone(forge::glyphs::bot(bot.status).tone);
    let (words, style) = match bot.status {
        BotStatus::Running => ("working".into(), tone),
        BotStatus::Queued => ("queued".into(), tone),
        BotStatus::Waiting => ("asking you".into(), tone),
        BotStatus::Interrupted => ("interrupted".into(), tone),
        BotStatus::Idle => match app.runs_of(&bot.id).next() {
            Some(run) if run.status == RunStatus::Failed => {
                let at = clock(run.created_at_ms);
                (format!("× run #{} failed, {at}", run.number), t.bad)
            }
            _ => (String::new(), t.muted),
        },
    };
    let notes = usize::try_from(bot.notes).unwrap_or(usize::MAX);
    let notes = (notes > 0).then(|| counted(notes, "note"));
    let said = [(!words.is_empty()).then_some(words), notes];
    let words = said.into_iter().flatten().collect::<Vec<_>>().join(" · ");
    (words, style)
}

/// What a run works on: its card, by its title where it's known, or else
/// the run's own number.
fn work(app: &App, run: &RunSummary) -> String {
    let Some(card) = run.card else {
        return format!("run #{}", run.number);
    };
    let today = app.factory.used().into_iter().flat_map(|u| &u.by_card);
    let mut titled = today.filter(|used| used.card == Some(card));
    match titled.find_map(|used| used.title.as_deref()) {
        Some(title) => format!("#{card} {}", clean(title)),
        None => format!("#{card}"),
    }
}

fn routines(lines: &mut Lines<'_>, app: &App) {
    let tab = &app.routines;
    let shown = tab.shown();
    lines.heading("routines");
    if tab.list.is_none() && tab.unlisted().is_none() {
        lines.say("Loading the routines…");
    } else if tab.list.is_some() && shown.is_empty() {
        lines.say(
            "No routines yet. Each is a file in the factory's routines/ that says what \
             starts which bot.",
        );
    }
    let now = jiff::Timestamp::now().as_millisecond();
    let columns = super::routines::Columns::of(tab, lines.room(), now);
    for a in shown {
        let said = columns.said(a, lines.t);
        let mark = match a.switch {
            RoutineSwitch::Tripped => vec![Span::styled(" ×", lines.t.bad)],
            RoutineSwitch::On | RoutineSwitch::Off => Vec::new(),
        };
        let came = tab.said_of(&a.name);
        let came = came.map(|said| super::routines::came_of_it(said, lines.t));
        let item = Item::Routine(a.name.clone());
        lines.line(&item, mark, said, came.as_slice());
    }
}

fn history(lines: &mut Lines<'_>, app: &App) {
    lines.heading("history");
    let newest = app.runs.first().map(|run| {
        let look = forge::glyphs::run(forge::cards::shown(run.status, run.wait_reason));
        let who = format!("#{} {}", run.number, clean(&run.bot));
        format!("newest {who} · {} {}", look.glyph, run.status)
    });
    let t = lines.t;
    let room = lines.room();
    let mut line = |item, said: &str| {
        let said = Span::styled(tail_cut(said, room), t.muted);
        lines.line(item, Vec::new(), vec![said], &[]);
    };
    line(&Item::Runs, newest.as_deref().unwrap_or("none yet"));
    line(&Item::Log, "everything that happened");
}

fn connections(lines: &mut Lines<'_>, app: &App) {
    if app.secrets.servers.is_empty() {
        return;
    }
    lines.heading("connections");
    for server in &app.secrets.servers {
        let (words, style) = connected(server, lines.t);
        let said = Span::styled(tail_cut(words, lines.room()), style);
        let item = Item::Connection(server.id.clone());
        lines.line(&item, Vec::new(), vec![said], &[]);
    }
}

/// Whether bots can use a server from this Mac, in words: one that's
/// ready is started when a run needs it, as its detail says.
fn connected(server: &McpServerInfo, t: &Theme) -> (&'static str, Style) {
    match (&server.last_error, server.connected) {
        (_, false) => ("! needs connecting on this Mac", t.accent),
        (Some(_), true) => ("× failed", t.bad),
        (None, true) if server.running => ("running", t.muted),
        (None, true) => ("ready", t.muted),
    }
}

fn used(lines: &mut Lines<'_>, app: &App) {
    lines.heading("usage");
    let t = lines.t;
    let (said, week) = match &app.factory.usage {
        None => (Span::styled("loading…", t.muted), None),
        Some(Err(_)) => (Span::styled("× can't be read", t.bad), None),
        Some(Ok(usage)) => {
            let week = usage.week.iter().map(|day| day.used.tokens).sum();
            let week = format!("{} this week", short_count(week));
            (
                Span::styled(usage::total(usage), t.text),
                Some((week, t.muted)),
            )
        }
    };
    lines.line(&Item::Usage, Vec::new(), vec![said], week.as_slice());
}

#[cfg(test)]
pub(in crate::tui) mod tests;
