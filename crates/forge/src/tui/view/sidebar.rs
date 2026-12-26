//! The sidebar (ADR 58, "The sidebar" in docs/design/sidebar-screens.md):
//! every place under each other, the one you're in lit. From
//! [`SHOWN_FROM`] columns it stands left of the page; in a narrower terminal
//! the same rows have the whole screen once you ask for them.

use super::rows::{Row, paint_targets};
use super::text::tail_cut;
use super::{MARGIN, PICKED, Theme, avatar};
use crate::tui::app::{App, Connection};
use crate::tui::places::Place;
use crate::tui::spots::{List, Pane, Target};
use forge::columns::wide;
use forge::text::{clean, one_line};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::Span;

/// The width from which the sidebar stands beside the page: the page keeps
/// the 80 columns every page is drawn for.
pub(super) const SHOWN_FROM: u16 = 110;
/// The sidebar's cells, without the line at its right.
pub(super) const WIDTH: u16 = 29;
/// The cells its words have: from the third to the one before the last.
const WORDS: usize = (WIDTH - MARGIN - 1) as usize;
/// What a project that waits for you says.
const ASKS: &str = "◆ asks you";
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
    /// The place it is; none for a heading.
    place: Option<Place>,
}

/// The rows for a sidebar `height` rows tall. The blank rows between the
/// groups go first where they don't all fit; then the projects and the bots
/// scroll as one list between what waits and the last three.
fn rows(app: &App, t: &Theme, height: u16) -> Vec<Row> {
    let height = usize::from(height);
    let groups = groups(app, t);
    let lines: usize = groups.iter().map(Vec::len).sum();
    let apart = groups.len().saturating_sub(1);
    let bare = |group: Vec<Line>| group.into_iter().map(|line| line.row);
    if lines + apart <= height {
        let mut rows: Vec<Row> = Vec::with_capacity(lines + apart);
        for group in groups {
            if !rows.is_empty() {
                rows.push(Row::blank());
            }
            rows.extend(bare(group));
        }
        return rows;
    }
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
    let lit = app.place_lit();
    let at = listed.iter().position(|l| l.place.as_ref() == Some(&lit));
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
    let below = below.filter(|line| line.place.is_some()).count();
    let asks = listed.iter().enumerate().any(|(at, line)| {
        let asks = |place: &Place| matches!(place, Place::Project(name) if asks_you(app, name));
        !in_view.contains(&at) && line.place.as_ref().is_some_and(asks)
    });
    let mut rows: Vec<Row> = listed
        .into_iter()
        .skip(top)
        .take(shown)
        .map(|line| line.row)
        .collect();
    let right = asks.then_some(("asks you", t.accent));
    let words = vec![Span::styled(format!("↓ {below} more"), t.muted)];
    rows.push(Row::new(MARGIN, fitted(words, right)).on(Target::More(1)));
    rows
}

/// Whether project `name` waits for your answer.
fn asks_you(app: &App, name: &str) -> bool {
    app.projects
        .named(name)
        .is_some_and(|project| project.waits)
}

/// The groups of the sidebar, each with its heading. One with no place in
/// it isn't there.
fn groups(app: &App, t: &Theme) -> Vec<Vec<Line>> {
    let mut first = Vec::new();
    let mut projects = Vec::new();
    let mut bots = Vec::new();
    let mut last = Vec::new();
    for place in app.places() {
        let group = match place {
            Place::Waiting => &mut first,
            Place::Project(_) => &mut projects,
            Place::Bot(_) => &mut bots,
            Place::Knowledge | Place::Factory | Place::Settings => &mut last,
        };
        group.push(line(app, t, place));
    }
    for (name, group) in [("projects", &mut projects), ("bots", &mut bots)] {
        if !group.is_empty() {
            let row = Row::text(MARGIN, name, t.muted);
            group.insert(0, Line { row, place: None });
        }
    }
    let all = [first, projects, bots, last].into_iter();
    all.filter(|group| !group.is_empty()).collect()
}

/// The row of `place`, lit if you're in it.
fn line(app: &App, t: &Theme, place: Place) -> Line {
    let lit = app.place_lit() == place;
    let name = if lit { t.strong } else { t.text };
    let spans = match &place {
        Place::Waiting => waiting(app, t, name),
        Place::Project(project) => {
            let asks = asks_you(app, project).then_some((ASKS, t.accent));
            let words = vec![Span::styled(one_line(project), name)];
            fitted(words, asks)
        }
        Place::Bot(bot) => {
            let mut words = avatar::face(app, t, bot);
            words.push(Span::raw(" "));
            words.push(Span::styled(clean(bot), name));
            fitted(words, None)
        }
        Place::Knowledge => vec![Span::styled("knowledge", name)],
        Place::Settings => vec![Span::styled("settings", name)],
        Place::Factory => {
            let of = match &app.connection {
                Connection::Connected { factory, .. } => clean(factory),
                _ => String::new(),
            };
            let room = WORDS - wide("factory") - 2;
            let of = tail_cut(&of, room);
            fitted(vec![Span::styled("factory", name)], Some((&of, t.muted)))
        }
    };
    let mut row = Row::new(MARGIN, spans).on(Target::Place(place.clone()));
    if lit {
        row = row.marked(PICKED, t.accent);
        // Without color the mark and the bold name light it; reversed, it
        // says that the keys are here.
        let style = if app.settings.colored() || !app.out_of_the_page() {
            t.panel
        } else {
            t.picked
        };
        row = row.fill(0, WIDTH, style);
    }
    Line {
        row,
        place: Some(place),
    }
}

/// `◆ waiting` and how many do.
fn waiting(app: &App, t: &Theme, name: Style) -> Vec<Span<'static>> {
    let waits = app.waiting();
    let mark = if waits == 0 { t.muted } else { t.accent };
    let words = vec![Span::styled("◆", mark), Span::styled(" waiting", name)];
    let count = waits.to_string();
    let count = (waits > 0).then_some((count.as_str(), t.accent));
    fitted(words, count)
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
