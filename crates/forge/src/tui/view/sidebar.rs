//! The sidebar (ADR 58, "The sidebar" in docs/design/sidebar-screens.md):
//! every place under each other, the one you're in lit. It stands left of the
//! page; in a terminal too narrow for that (`Panes::has_sidebar`) the same
//! rows have the whole screen once you ask for them.

use super::cursor::Cursor;
use super::rows::{Row, paint_targets};
use super::text::tail_cut;
use super::{MARGIN, Theme, avatar};
use crate::tui::app::{App, Connection};
use crate::tui::focus::KeysOn;
use crate::tui::places::{Place, Stop};
use crate::tui::spots::{List, Pane, Target};
use forge::columns::wide;
use forge::text::{clean, one_line};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::Span;

/// The sidebar's cells, without the line at its right: the page beside it
/// keeps the 80 columns every page is drawn for.
pub(super) const WIDTH: u16 = 29;
/// The cells its words have: from the third to the one before the last.
const WORDS: usize = (WIDTH - MARGIN - 1) as usize;
/// The cells before every name, so the names share a column: a bot's face, a
/// mark in the middle of as many cells or nothing, and a blank one.
const MARKS: usize = 4;
/// The mark of what waits for you.
const WAITS: &str = " ◆ ";
/// The mark of a row that asks for something new.
const NEW: &str = " + ";
/// No mark.
const NONE: &str = "   ";
/// What a project that waits for you says, beside its `◆`.
const ASKS: &str = "asks you";
/// The last places, which stay while the others scroll.
const LAST: usize = 3;

/// Draw the places in `area`.
pub(super) fn sidebar(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    app.spots.pane(area, Pane::Places);
    paint_targets(frame, &app.spots, area, &rows(app, t, area.height));
}

/// What stands on one row, before it's fitted.
struct Line {
    row: Row,
    /// What `↑` and `↓` stop at there; none for a heading.
    stop: Option<Stop>,
}

impl Line {
    fn is_bot(&self) -> bool {
        matches!(self.stop, Some(Stop::Place(Place::Bot(_))))
    }
}

/// The rows for a sidebar `height` rows tall. Two bots have a blank row
/// between them and two groups have two, so a group still shows as one.
/// Where that doesn't fit, the groups have one; then the bots have none,
/// then the groups; then the projects and the bots scroll as one list
/// between what waits and the last three.
fn rows(app: &App, t: &Theme, height: u16) -> Vec<Row> {
    let height = usize::from(height);
    let groups = groups(app, t);
    let lines: usize = groups.iter().map(Vec::len).sum();
    let gaps = groups.len().saturating_sub(1);
    let grouped = lines + gaps;
    let bots = groups.iter().flatten().filter(|line| line.is_bot()).count();
    let apart = grouped + bots.saturating_sub(1);
    let bots_apart = apart <= height;
    let gap = if apart + gaps <= height { 2 } else { 1 };
    if grouped <= height {
        let mut rows: Vec<Row> = Vec::with_capacity(height);
        for group in groups {
            if !rows.is_empty() {
                rows.extend(vec![Row::blank(); gap]);
            }
            let mut under_bot = false;
            for line in group {
                // Faces fill their rows, so two under each other would touch.
                if bots_apart && under_bot {
                    rows.push(Row::blank());
                }
                under_bot = line.is_bot();
                rows.push(line.row);
            }
        }
        return rows;
    }
    let bare = |lines: Vec<Line>| lines.into_iter().map(|line| line.row);
    let mut lines: Vec<Line> = groups.into_iter().flatten().collect();
    if lines.len() <= height {
        return bare(lines).collect();
    }
    let last = lines.split_off(lines.len().saturating_sub(LAST));
    let listed = lines.split_off(1.min(lines.len()));
    let room = height.saturating_sub(lines.len() + last.len());
    let mut rows: Vec<Row> = bare(lines).collect();
    rows.extend(scrolled(app, t, listed, room));
    rows.extend(bare(last));
    rows
}

/// The rows of `listed` that `room` rows show. The last of them counts the
/// places below, and says if a project out of view asks you.
fn scrolled(app: &App, t: &Theme, listed: Vec<Line>, room: usize) -> Vec<Row> {
    let lit = app.stop_lit();
    let at = listed.iter().position(|l| l.stop.as_ref() == Some(&lit));
    let shown = room.saturating_sub(1);
    let last_top = app.spots.last_top(List::Places);
    // Turned with the wheel, it stays where that left it.
    let keep = match at.filter(|_| !app.moves.turned) {
        Some(at) => at..at + 1,
        None => last_top..last_top,
    };
    let len = listed.len();
    let mut top = app.spots.top(List::Places, keep, len, shown);
    if top + room >= len {
        top = len.saturating_sub(room);
        return listed.into_iter().skip(top).map(|line| line.row).collect();
    }
    let in_view = top..top + shown;
    let below = listed[in_view.end..].iter();
    let below = below.filter(|line| matches!(line.stop, Some(Stop::Place(_))));
    let below = below.count();
    let asks = listed.iter().enumerate().any(|(at, line)| {
        let asks = matches!(
            &line.stop,
            Some(Stop::Place(Place::Project(name))) if asks_you(app, name)
        );
        !in_view.contains(&at) && asks
    });
    let mut rows: Vec<Row> = listed
        .into_iter()
        .skip(top)
        .take(shown)
        .map(|line| line.row)
        .collect();
    let right = asks.then_some(("asks you", t.accent));
    let words = vec![Span::styled(format!(" ↓  {below} more"), t.muted)];
    rows.push(Row::new(MARGIN, fitted(words, right)).on(Target::More(1)));
    rows
}

/// Whether project `name` waits for your answer.
fn asks_you(app: &App, name: &str) -> bool {
    app.projects
        .named(name)
        .is_some_and(|project| project.waits)
}

/// The groups of the sidebar, each with its heading. One with nothing in it
/// isn't there.
fn groups(app: &App, t: &Theme) -> Vec<Vec<Line>> {
    let mut first = Vec::new();
    let mut projects = Vec::new();
    let mut bots = Vec::new();
    let mut last = Vec::new();
    for stop in app.stops() {
        let group = match &stop {
            Stop::Place(Place::Waiting) => &mut first,
            Stop::Place(Place::Project(_)) | Stop::NewProject => &mut projects,
            Stop::Place(Place::Bot(_)) => &mut bots,
            Stop::Place(Place::Knowledge | Place::Factory | Place::Settings) => &mut last,
        };
        group.push(line(app, t, stop));
    }
    for (name, group) in [("projects", &mut projects), ("bots", &mut bots)] {
        if !group.is_empty() {
            let row = Row::text(MARGIN, name, t.muted);
            group.insert(0, Line { row, stop: None });
        }
    }
    let all = [first, projects, bots, last].into_iter();
    all.filter(|group| !group.is_empty()).collect()
}

/// The row of `stop`; the one you're on is lit while the keys are there.
fn line(app: &App, t: &Theme, stop: Stop) -> Line {
    let lit = app.stop_lit() == stop;
    let (spans, target) = match &stop {
        Stop::Place(place) => (
            place_words(app, t, place, lit),
            Target::Place(place.clone()),
        ),
        Stop::NewProject => {
            let says = if lit { t.strong } else { t.muted };
            let words = vec![
                Span::styled(NEW, t.muted),
                Span::raw(" "),
                Span::styled("new project", says),
            ];
            (words, Target::NewProject)
        }
    };
    let mut row = Row::new(MARGIN, spans).on(target);
    if lit {
        row = Cursor::of(app, KeysOn::Places).row(t, row, WIDTH);
    }
    Line {
        row,
        stop: Some(stop),
    }
}

/// What stands on the row of `place`.
fn place_words(app: &App, t: &Theme, place: &Place, lit: bool) -> Vec<Span<'static>> {
    let name = if lit { t.strong } else { t.text };
    let (mark, says, right) = match place {
        Place::Waiting => {
            let waits = app.waiting();
            let style = if waits == 0 { t.muted } else { t.accent };
            let count = (waits > 0).then(|| (waits.to_string(), t.accent));
            (Span::styled(WAITS, style), "waiting".into(), count)
        }
        Place::Project(project) if asks_you(app, project) => {
            let asks = Some((ASKS.into(), t.accent));
            (Span::styled(WAITS, t.accent), one_line(project), asks)
        }
        Place::Project(project) => (Span::raw(NONE), one_line(project), None),
        Place::Bot(bot) => (avatar::still(app, t, bot), clean(bot), None),
        Place::Knowledge => (Span::raw(NONE), "knowledge".into(), None),
        Place::Settings => (Span::raw(NONE), "settings".into(), None),
        Place::Factory => {
            let of = match &app.connection {
                Connection::Connected { factory, .. } => clean(factory),
                _ => String::new(),
            };
            let of = tail_cut(&of, WORDS - MARKS - wide("factory") - 2);
            (Span::raw(NONE), "factory".into(), Some((of, t.muted)))
        }
    };
    let words = vec![mark, Span::raw(" "), Span::styled(says, name)];
    let right = right.as_ref().map(|(says, style)| (says.as_str(), *style));
    fitted(words, right)
}

/// `words` and what stands `right` of them, which ends in the last cell
/// before the sidebar's edge; the last of the words is cut before that is.
fn fitted(mut words: Vec<Span<'static>>, right: Option<(&str, Style)>) -> Vec<Span<'static>> {
    let right = right.filter(|(says, _)| !says.is_empty());
    let taken = right.map_or(0, |(says, _)| wide(says) + 1);
    let before: usize = words.iter().rev().skip(1).map(Span::width).sum();
    if let Some(last) = words.last_mut() {
        let cut = tail_cut(&last.content, WORDS.saturating_sub(before + taken));
        *last = Span::styled(cut, last.style);
    }
    if let Some((says, style)) = right {
        let used: usize = words.iter().map(Span::width).sum();
        words.push(Span::raw(" ".repeat(WORDS - used - wide(says))));
        words.push(Span::styled(says.to_string(), style));
    }
    words
}

#[cfg(test)]
mod tests;
