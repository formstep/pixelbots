//! The chat sidebar (spec §17.2): the lead, what waits on you, the projects,
//! each with how many of its cards are left or that it asks you, the row
//! that opens the quiet ones, then the other bots of what's picked, each
//! with what it's on. What a row says of its name stands at the right edge.
//!
//! The projects and the bots are two lists, and each is cut by itself: it
//! follows the open chat, and its last row counts what's out of view.

mod bots;
#[cfg(test)]
mod tests;

use super::chrome::{Grip, edge};
use super::rows::{Row, paint_targets};
use super::text::{left_out, tail_cut};
use super::{MARGIN, PICKED, Theme, avatar};
use crate::tui::app::{App, Focus, Screen};
use crate::tui::roll_call;
use crate::tui::side::{Row as SideRow, Side};
use crate::tui::spots::{self, Pane, Target};
use crate::tui::wheel;
use forge::columns::wide;
use forge::text::clean;
use forge_proto::{BotInfo, BotStatus, LEAD_CHAT, ProjectInfo, RunStatus};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::Span;

/// The fewest rows of a cut list that spare one to count the rest.
const COUNTED: usize = 3;

/// The sidebar in `area`; `rule` is the column of its edge, which you can
/// drag.
pub(super) fn sidebar(frame: &mut Frame<'_>, app: &App, t: &Theme, [area, rule]: [Rect; 2]) {
    listed(frame, app, t, area);
    let grip = if app.panes.dragging {
        Grip::Held
    } else {
        Grip::Free
    };
    edge(frame, t, rule, grip);
    // The column on each side is easier to hit.
    let near = Rect {
        x: rule.x.saturating_sub(1),
        width: 3,
        ..rule
    };
    app.spots.note(near, Target::Edge);
}

/// Its rows: the lead, Waiting, the projects and the other bots.
fn listed(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    let across = area.width;
    let mut rows = vec![Row::blank(); usize::from(super::roomy(app, area))];
    rows.extend([lead(app, t, across), waiting(app, t, across)]);
    let room = usize::from(area.height).saturating_sub(rows.len());
    let projects = projects(app, t, across);
    let bots = bots::bots(app, t, across);
    let [above, below] = shared(room, &projects, &bots);
    rows.extend(projects.fitted(app, t, above, across));
    let split = u16::try_from(rows.len()).unwrap_or(u16::MAX);
    rows.extend(bots.fitted(app, t, below, across));
    paint_targets(frame, &app.spots, area, &rows);
    let split = split.min(area.height);
    let upper = Rect {
        height: split,
        ..area
    };
    let lower = Rect {
        y: area.y + split,
        height: area.height - split,
        ..area
    };
    app.spots.pane(upper, Pane::Sidebar(Side::Projects));
    app.spots.pane(lower, Pane::Sidebar(Side::Bots));
}

/// The rows of `room` that the projects and the bots get. The bots have
/// half at most, the odd one being the projects', and what either doesn't
/// use goes to the other. The open bot's row always shows.
fn shared(room: usize, projects: &List, bots: &List) -> [usize; 2] {
    let most = (room / 2).max(room.saturating_sub(projects.height()));
    let least = usize::from(bots.open.is_some());
    let bots = bots.height().min(most.max(least));
    [room.saturating_sub(bots), bots]
}

/// One of the two lists, whole.
struct List {
    side: Side,
    heading: &'static str,
    rows: Vec<Row>,
    /// Which of them is open, if one is.
    open: Option<usize>,
    /// Which of them ask you.
    asks: Vec<usize>,
    /// The row under it, which isn't cut.
    foot: Option<Row>,
}

impl List {
    /// The rows it takes in full, a blank one and its heading first; none
    /// if there's nothing in it.
    fn height(&self) -> usize {
        match self.rows.len() + usize::from(self.foot.is_some()) {
            0 => 0,
            rows => rows + 2,
        }
    }

    /// Its rows in `room`: all of them, or those you turned the wheel to or
    /// that keep the open one in view, over a row that counts the rest. In
    /// a very low terminal the row under it, its heading and the blank one
    /// give way to it.
    fn fitted(self, app: &App, t: &Theme, room: usize, across: u16) -> Vec<Row> {
        if room == 0 || self.height() == 0 {
            return Vec::new();
        }
        let foot = self.foot.filter(|_| room > 1 || self.rows.is_empty());
        let under = usize::from(foot.is_some());
        let over = room.saturating_sub(under + 1).min(2);
        let mut fitted = Vec::new();
        if over == 2 {
            fitted.push(Row::blank());
        }
        if over > 0 {
            fitted.push(Row::text(MARGIN, self.heading, t.muted));
        }
        let left = room - over - under;
        let len = self.rows.len();
        let counted = len > left && left >= COUNTED;
        let shown = len.min(left - usize::from(counted));
        let list = spots::List::Sidebar(self.side);
        let keep = self.open.map_or(0..0, |at| at..at + 1);
        let follows = || app.spots.top(list, keep, len, shown);
        let turned = app.turned.of(self.side).map(|from| from.min(len - shown));
        let top = turned.unwrap_or_else(follows);
        app.spots.scrolled(list, top);
        let end = top + shown;
        fitted.extend(self.rows.into_iter().skip(top).take(shown));
        if counted {
            let hidden = |at: &usize| *at < top || *at >= end;
            let asks = self.asks.iter().any(hidden);
            // A click goes on down, and back up from the end.
            let page = wheel::page(shown);
            let page = if end < len { page } else { -page };
            fitted.push(rest([top, len - end], asks, t, across).on(Target::More(page)));
        }
        fitted.extend(foot);
        fitted
    }
}

/// How many rows are out of view `above` and `below`, and that one of them
/// asks you: that says itself whatever room there is, and the counts in
/// short where it leaves them little.
fn rest([above, below]: [usize; 2], asks: bool, t: &Theme, across: u16) -> Row {
    let said = asks.then(|| asks_you(t));
    let taken = said.as_ref().map_or(0, |said| said.width() + 1);
    let room = usize::from(width(across)).saturating_sub(taken);
    let long = left_out(above, below);
    let short = long.replace(" more", "");
    let counts = [long, short].into_iter().find(|text| wide(text) <= room);
    let counts = Span::styled(counts.unwrap_or_default(), t.muted);
    Row::new(MARGIN, apart(vec![counts], said, across))
}

/// The columns of a row's text in a sidebar `across` columns wide.
fn width(across: u16) -> u16 {
    across.saturating_sub(MARGIN * 2)
}

/// `name`, and `said` of it at the right edge.
fn apart(
    mut name: Vec<Span<'static>>,
    said: Option<Span<'static>>,
    across: u16,
) -> Vec<Span<'static>> {
    if let Some(said) = said {
        let used = name.iter().map(Span::width).sum::<usize>() + said.width();
        let gap = usize::from(width(across)).saturating_sub(used);
        name.extend([Span::raw(" ".repeat(gap)), said]);
    }
    name
}

fn asks_you(t: &Theme) -> Span<'static> {
    Span::styled("asks you", t.accent)
}

/// Whether `row` is what's open.
fn is_open(app: &App, row: &SideRow) -> bool {
    app.side_row() == *row
}

/// The row of the chat `name`: lit across while it's open, and marked while
/// `↑/↓` move from it.
fn chat_row(app: &App, t: &Theme, name: &str, spans: Vec<Span<'static>>, across: u16) -> Row {
    let row = Row::new(MARGIN, spans).on(Target::Chat(name.into()));
    if !is_open(app, &SideRow::Chat(name.into())) {
        return row;
    }
    let navigating = app.focus == Focus::Navigating && app.screen == Screen::Chat;
    let row = if navigating {
        row.marked(PICKED, t.accent)
    } else {
        row
    };
    row.fill(0, across, t.picked)
}

/// How the name of a project is written: bold if it's picked and Waiting,
/// the quiet ones or a bot's chat is open over it, as its row isn't lit
/// then.
fn place_style(app: &App, t: &Theme, name: &str) -> Style {
    if app.picked() == name && !is_open(app, &SideRow::Chat(name.into())) {
        t.strong
    } else {
        t.text
    }
}

/// The lead by its spark and its name, and that something in its chat asks
/// you, unless you're there, or else that it works.
fn lead(app: &App, t: &Theme, across: u16) -> Row {
    let open = is_open(app, &SideRow::Chat(LEAD_CHAT.into()));
    let asks = || {
        let mut asks = app.asks.iter();
        asks.any(|ask| ask.channel.as_deref() == Some(LEAD_CHAT))
    };
    let lead = app.lead();
    let bot = app.bots.iter().find(|bot| Some(bot.id.as_str()) == lead);
    // That it reads for your `@all` isn't said here.
    let runs = |bot: &BotInfo| {
        let own = app.runs.iter().filter(|run| run.bot == bot.id);
        let mut own = own.filter(|run| !roll_call::is_of_one(run));
        bot.status == BotStatus::Running || own.any(|run| run.status == RunStatus::Running)
    };
    let works = bot.is_some_and(runs);
    let said = if !open && asks() {
        Some(asks_you(t))
    } else {
        works.then(|| Span::styled("working", t.good))
    };
    let taken = said.as_ref().map_or(0, |said| said.width() + 1);
    let room = usize::from(width(across)).saturating_sub(taken);
    let row = chat_row(
        app,
        t,
        LEAD_CHAT,
        apart(leads_name(app, t, room), said.clone(), across),
        across,
    );
    // An idle one's name alone says so.
    let says = |bot: &&BotInfo| match said {
        Some(ref said) => said.content == "working",
        None => bot.status == BotStatus::Idle,
    };
    match bot.filter(says) {
        Some(bot) if !app.only_reads(bot) => row.saying_work_of(&bot.id),
        _ => row,
    }
}

/// The lead's spark and its name in `room` columns.
pub(super) fn leads_name(app: &App, t: &Theme, room: usize) -> Vec<Span<'static>> {
    let Some(lead) = app.lead() else {
        return vec![Span::styled(tail_cut("the lead", room), t.strong)];
    };
    let name = tail_cut(&app.shown_as(lead), room.saturating_sub(2));
    vec![
        avatar::mark(app, t, lead),
        Span::raw(" "),
        Span::styled(name, t.strong),
    ]
}

/// The projects, and the row that opens the quiet ones.
fn projects(app: &App, t: &Theme, across: u16) -> List {
    let projects: Vec<&ProjectInfo> = app.listed_projects().collect();
    let row = |project: &&ProjectInfo| self::project(app, t, project, across);
    let mut rows: Vec<Row> = projects.iter().map(row).collect();
    if app.projects.asked.is_none() {
        rows = vec![Row::text(MARGIN, "loading…", t.muted)];
    }
    let numbered = || projects.iter().enumerate();
    let mut open = numbered().filter(|(_, p)| is_open(app, &SideRow::Chat(p.name.clone())));
    let asks = numbered().filter(|(_, p)| p.waits);
    List {
        side: Side::Projects,
        heading: "projects",
        open: open.next().map(|(at, _)| at),
        asks: asks.map(|(at, _)| at).collect(),
        foot: quiet(app, t, across),
        rows,
    }
}

/// A project, with how many of its cards are left, or that it asks you: the
/// one you're in says that in its chat, and keeps its count.
fn project(app: &App, t: &Theme, project: &ProjectInfo, across: u16) -> Row {
    let open = is_open(app, &SideRow::Chat(project.name.clone()));
    let said = match project.open {
        _ if project.waits && !open => Some(asks_you(t)),
        0 => None,
        cards => Some(Span::styled(format!("{cards} left"), t.muted)),
    };
    let taken = said.as_ref().map_or(0, |said| said.width() + 1);
    let room = usize::from(width(across)).saturating_sub(taken);
    let name = tail_cut(&clean(&project.name), room);
    let name = Span::styled(name, place_style(app, t, &project.name));
    chat_row(
        app,
        t,
        &project.name,
        apart(vec![name], said, across),
        across,
    )
}

/// `12 quiet`, marked and lit like an open chat while their page is open.
fn quiet(app: &App, t: &Theme, across: u16) -> Option<Row> {
    let count = app.quiet_projects().count();
    let row = Row::text(MARGIN, format!("{count} quiet"), t.muted).on(Target::Quiet);
    let row = page_row(app, t, &SideRow::Quiet, row, across);
    (count > 0).then_some(row)
}

/// `◆ waiting`, lit while something waits: how many, the header says.
/// Marked and filled like an open chat while Waiting is open.
fn waiting(app: &App, t: &Theme, across: u16) -> Row {
    let spans = if app.waiting() == 0 {
        vec![Span::styled("◆ waiting", t.muted)]
    } else {
        vec![
            Span::styled("◆", t.accent),
            Span::styled(" waiting", t.strong),
        ]
    };
    let row = Row::new(MARGIN, spans).on(Target::Waiting);
    page_row(app, t, &SideRow::Waiting, row, across)
}

/// `row`, which opens a page over the chat: `which` while it's open.
fn page_row(app: &App, t: &Theme, which: &SideRow, row: Row, across: u16) -> Row {
    if is_open(app, which) {
        row.marked(PICKED, t.accent).fill(0, across, t.picked)
    } else {
        row
    }
}
