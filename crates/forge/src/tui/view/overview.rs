//! The page of all projects (spec §17.2, ADR 54): a block of two or three
//! rows for each, with what it's about if that's written down, its cards by
//! column, who's at work on what and that it asks you. It scrolls by whole
//! blocks, and what's out of view is counted under them.

use super::links::{link, note_links};
use super::rows::{Row, paint, paint_targets};
use super::text::{left_out, tail_cut, wrap_under};
use super::{MARGIN, Theme, avatar, inside, lit, roomy};
use crate::tui::app::{App, Connection};
use crate::tui::spots::{List, Listed, Pane, Target};
use forge::cards;
use forge::columns::wide;
use forge::text::clean;
use forge_proto::{BotInfo, BotStatus, ProjectInfo};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::Span;
use std::ops::Range;

/// The width from which a block isn't as wide as the screen, and says more
/// than one bot.
const WIDE: u16 = 120;
/// How wide a block is from there on.
const BLOCK: u16 = 106;
/// The width under which a project's cards push out who's at work on them.
const NARROW: u16 = 64;
/// The fewest cells between the two sides of a row.
const APART: usize = 2;
/// The most rows of one block: the row under them gives way to it.
const LEAST: usize = 3;

type Spans = Vec<Span<'static>>;

pub(super) fn overview(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    let projects = app.overview_projects();
    let mut rows = vec![Row::blank(); pad(app, area)];
    if projects.is_empty() {
        rows.extend(nothing(app, t, usize::from(inside(area).width)));
        return paint(frame, area, &rows);
    }
    let laid = Laid::of(app, &projects, area);
    app.spots.scrolled(List::Overview, laid.shown.start);
    let at = app.overview_at();
    let mut blocks = Vec::new();
    for (i, project) in projects
        .iter()
        .enumerate()
        .take(laid.shown.end)
        .skip(laid.shown.start)
    {
        let its = block(app, t, project, area.width);
        blocks.extend(if at == Some(i) {
            lit(app, t, its, across(area.width))
        } else {
            its
        });
        blocks.push(Row::blank());
    }
    blocks.truncate(laid.room);
    rows.extend(blocks);
    if laid.counted {
        rows.push(rest(&projects, &laid.shown, t));
    }
    paint_targets(frame, &app.spots, area, &rows);
    note_links(app, t, area, &rows);
    app.spots.pane(area, Pane::List);
}

/// How many projects are in view, as the page is laid out now.
pub(super) fn shown(app: &App, area: Rect) -> usize {
    Laid::of(app, &app.overview_projects(), area).shown.len()
}

/// The blank rows on top.
fn pad(app: &App, area: Rect) -> usize {
    usize::from(roomy(app, area))
}

/// How wide a block is in a page `width` columns wide.
fn across(width: u16) -> u16 {
    if width < WIDE { width } else { BLOCK }
}

/// Which of the projects are in view.
struct Laid {
    shown: Range<usize>,
    /// The rows they have.
    room: usize,
    /// Whether a row under them counts the others.
    counted: bool,
}

impl Laid {
    fn of(app: &App, projects: &[&ProjectInfo], area: Rect) -> Self {
        let room = usize::from(area.height).saturating_sub(pad(app, area));
        // A blank row after each parts it from the next: the last needs none.
        let height = |project: &&ProjectInfo| 3 + usize::from(about(project).is_some());
        let heights: Vec<usize> = projects.iter().map(height).collect();
        if heights.iter().sum::<usize>() <= room + 1 {
            return Self {
                shown: 0..heights.len(),
                room,
                counted: false,
            };
        }
        let counted = room > LEAST;
        let room = room - usize::from(counted);
        let at = app.overview_at().unwrap_or(0);
        let top = app.spots.last_top(List::Overview);
        Self {
            shown: window(&heights, at, top, room),
            room,
            counted,
        }
    }
}

/// Which projects of these `heights` show in `room` rows: from `top` on, or as
/// little from there as brings the one `at` into view whole. The end leaves
/// no room unused, and one shows at least.
fn window(heights: &[usize], at: usize, top: usize, room: usize) -> Range<usize> {
    let Some(last) = heights.len().checked_sub(1) else {
        return 0..0;
    };
    // The first one from which those before `end` show.
    let first = |end: usize| {
        let (mut from, mut left) = (end, room);
        while from > 0 && heights[from - 1] <= left {
            from -= 1;
            left -= heights[from];
        }
        from.min(end - 1)
    };
    let top = top.max(first(at + 1)).min(at).min(first(last + 1));
    let mut left = room.saturating_sub(heights[top]);
    let after = heights[top + 1..].iter().take_while(|height| {
        let fits = **height <= left;
        left = left.saturating_sub(**height);
        fits
    });
    top..top + 1 + after.count()
}

/// How many projects are out of view, and that one of them asks you. A click
/// goes on down, and back up from the end.
fn rest(projects: &[&ProjectInfo], shown: &Range<usize>, t: &Theme) -> Row {
    let (above, below) = (&projects[..shown.start], &projects[shown.end..]);
    let mut spans = vec![Span::styled(left_out(above.len(), below.len()), t.muted)];
    if above.iter().chain(below).any(|project| project.waits) {
        spans.extend([Span::raw("   "), Span::styled("asks you", t.accent)]);
    }
    let page = shown.len().max(1).cast_signed();
    let page = if below.is_empty() { -page } else { page };
    Row::new(MARGIN, spans).on(Target::More(page))
}

/// A project: its name and that it asks you, what it's about if that's
/// written down, and its cards with who's at work on them.
fn block(app: &App, t: &Theme, project: &ProjectInfo, width: u16) -> Vec<Row> {
    let room = usize::from(across(width).saturating_sub(MARGIN * 2));
    let asks = Span::styled("◆ asks you", t.accent);
    let asks = Vec::from_iter(project.waits.then_some(asks));
    let name = tail_cut(&clean(&project.name), left_of(&asks, room));
    let name = Row::new(
        MARGIN,
        apart(vec![Span::styled(name, t.strong)], asks, room),
    );
    let about = about(project).map(|about| Row::text(MARGIN, tail_cut(&about, room), t.muted));
    let mut rows = vec![name];
    rows.extend(about);
    rows.push(facts(app, t, project, width, room));
    let rows = rows.into_iter();
    rows.map(|row| row.on(Listed::Overview(project.name.clone())))
        .collect()
}

/// What `project` is about, on one line; none where nothing is written.
fn about(project: &ProjectInfo) -> Option<String> {
    let about = clean(&project.about);
    let words: Vec<&str> = about.split_whitespace().collect();
    (!words.is_empty()).then(|| words.join(" "))
}

/// The columns `right` leaves for what stands at the left of a row.
fn left_of(right: &Spans, room: usize) -> usize {
    match columns(right) {
        0 => room,
        taken => room.saturating_sub(taken + APART),
    }
}

fn columns(spans: &Spans) -> usize {
    spans.iter().map(Span::width).sum()
}

/// `left`, and `right` at the end of the `room` columns.
fn apart(mut left: Spans, right: Spans, room: usize) -> Spans {
    if !right.is_empty() {
        let gap = room.saturating_sub(columns(&left) + columns(&right));
        left.push(Span::raw(" ".repeat(gap)));
        left.extend(right);
    }
    left
}

/// Its cards by column, and at the right who's at work on which. Where they
/// don't fit, fewer bots stand there, down to one, and then the last columns
/// go; in a narrow terminal the cards keep their room.
fn facts(app: &App, t: &Theme, project: &ProjectInfo, width: u16, room: usize) -> Row {
    let counts = counts(app, project);
    let style = if counts.is_some() { t.text } else { t.muted };
    let counts = counts.unwrap_or_else(|| vec!["no cards yet".into()]);
    let said = |many: usize| counts[..many].join(" · ");
    let at_work = at_work(app, project);
    let mut bots = if width < WIDE { 1 } else { at_work.len() }.min(at_work.len());
    let fits = |many: usize, bots: usize| {
        let right = on_cards(app, t, &at_work[..bots], width);
        wide(&said(many)) <= left_of(&right, room)
    };
    let mut many = counts.len();
    let least = usize::from(width >= NARROW);
    while bots > least && !fits(many, bots) {
        bots -= 1;
    }
    while many > 0 && !fits(many, bots) {
        many -= 1;
    }
    let left = vec![Span::styled(said(many), style)];
    let right = on_cards(app, t, &at_work[..bots], width);
    let row = Row::new(MARGIN, apart(left, right, room));
    let bots = at_work[..bots].iter();
    bots.fold(row, |row, (bot, _)| row.saying_work_of(&bot.id))
}

/// How many cards are in each column that has any: `ready 1`. None of a
/// project without a card, and nothing before its board is loaded.
fn counts(app: &App, project: &ProjectInfo) -> Option<Vec<String>> {
    let mut boards = app.board.boards.iter();
    let Some(board) = boards.find(|board| board.project == project.name) else {
        return Some(Vec::new());
    };
    let held = board.cards.iter().filter(|count| count.cards > 0);
    let held: Vec<String> = held
        .map(|count| format!("{} {}", cards::column(&count.column), count.cards))
        .collect();
    (!held.is_empty()).then_some(held)
}

/// `✢ developer on #61`, for each of `at_work`. A name has half of the page
/// at most, so that a long one leaves the cards some: it's cut, never the
/// card. The spark turns while the bot works, and is still while it asks you.
fn on_cards(app: &App, t: &Theme, at_work: &[(&BotInfo, u64)], width: u16) -> Spans {
    let mut spans = Vec::new();
    for (bot, card) in at_work {
        if !spans.is_empty() {
            spans.push(Span::styled(" · ", t.muted));
        }
        let card = format!("#{card}");
        let taken = wide("✢  on ") + wide(&card);
        let most = (usize::from(width) / 2).saturating_sub(taken);
        let name = tail_cut(&app.shown_as(&bot.id), most);
        spans.extend([
            if bot.status == BotStatus::Running {
                avatar::mark_writing(app, t, &bot.id)
            } else {
                avatar::mark(app, t, &bot.id)
            },
            Span::styled(format!(" {name} on "), t.muted),
            Span::styled(card, link(t)),
        ]);
    }
    spans
}

/// The bots at work on cards of `project` or asking you about one, each with
/// its card, by the cards' numbers.
fn at_work<'a>(app: &'a App, project: &ProjectInfo) -> Vec<(&'a BotInfo, u64)> {
    let mut at_work: Vec<(&BotInfo, u64)> = (app.bots.iter())
        .filter(|bot| matches!(bot.status, BotStatus::Running | BotStatus::Waiting))
        .filter_map(|bot| Some((bot, bot.card?)))
        .filter(|(_, card)| app.board.project_of(*card) == Some(project.name.as_str()))
        .collect();
    at_work.sort_by_key(|(_, card)| *card);
    at_work
}

/// What the page says while it has no project to list. Why they didn't load
/// goes on under its first word, not under its mark.
fn nothing(app: &App, t: &Theme, width: usize) -> Vec<Row> {
    let (mark, text, style) = match (&app.connection, &app.projects.asked) {
        (Connection::Lost, _) => (
            "",
            "Forge stopped, and is starting again. The projects come back with it.".into(),
            t.muted,
        ),
        (Connection::AnotherVersion, _) => (
            "",
            "Another version of Forge runs now. /quit, then open `forge` again.".into(),
            t.muted,
        ),
        (Connection::Refused(why), _) => ("", why.clone(), t.muted),
        (_, None) => ("", "loading the projects…".into(), t.muted),
        (_, Some(Err(why))) => ("× ", clean(why), t.bad),
        (_, Some(Ok(()))) => ("", "no projects yet".into(), t.muted),
    };
    let lines = wrap_under(mark, &text, width).into_iter();
    lines.map(|line| Row::text(MARGIN, line, style)).collect()
}

#[cfg(test)]
mod tests;
