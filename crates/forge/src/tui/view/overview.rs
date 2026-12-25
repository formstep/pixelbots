//! The page of all projects (spec §17.2, ADR 54): a block of two or three
//! rows for each, with what it's about if that's written down, its cards by
//! column, who's at work on what and that it asks you, then how many are
//! quiet, or each of those on a row of its own.
//!
//! It scrolls by whole blocks. What's out of view is counted under them, and
//! the row of the quiet ones stays at the end.

use super::links::{link, note_links};
use super::rows::{Row, paint, paint_targets};
use super::text::{clock, day, day_label, left_out, tail_cut, wrap};
use super::{MARGIN, PICKED, Theme, avatar, inside, roomy};
use crate::tui::app::{App, Connection, Focus};
use crate::tui::overview::{Entry, Quiet};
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
/// than one bot and when the project was last used.
const WIDE: u16 = 120;
/// How wide a block is from there on.
const BLOCK: u16 = 106;
/// The width under which a project's cards push out who's at work on them.
const NARROW: u16 = 64;
/// The fewest cells between the two sides of a row.
const APART: usize = 2;
/// The most rows of one block: what's under the page gives way to it.
const LEAST: usize = 3;

type Spans = Vec<Span<'static>>;

pub(super) fn overview(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    let entries = app.overview_entries();
    if entries.is_empty() {
        let mut rows = vec![Row::blank(); pad(app, area)];
        rows.extend(nothing(app, t, usize::from(inside(area).width)));
        return paint(frame, area, &rows);
    }
    let laid = Laid::of(app, &entries, area);
    app.spots.scrolled(List::Overview, laid.shown.start);
    let across = across(area.width);
    let at = app.overview_at();
    let mut rows = Vec::new();
    for (i, entry) in entries.iter().enumerate() {
        if !laid.shown.contains(&i) {
            continue;
        }
        let its = entry_rows(app, t, entry, area.width);
        rows.extend(if at == Some(i) {
            lit(app, t, its, across)
        } else {
            its
        });
        if matches!(entry, Entry::Project(_)) {
            rows.push(Row::blank());
        }
    }
    rows.truncate(laid.room);
    if laid.counted {
        rows.extend(rest(&entries, &laid.shown, t));
    }
    if let Some(last) = laid.last {
        let its = entry_rows(app, t, &entries[last], area.width);
        rows.extend(if at == Some(last) {
            lit(app, t, its, across)
        } else {
            its
        });
    }
    let mut all = vec![Row::blank(); pad(app, area)];
    all.extend(rows);
    paint_targets(frame, &app.spots, area, &all);
    note_links(app, t, area, &all);
    app.spots.pane(area, Pane::List);
}

/// How many entries are in view, as the page is laid out now.
pub(super) fn shown(app: &App, area: Rect) -> usize {
    let laid = Laid::of(app, &app.overview_entries(), area);
    laid.shown.len()
}

/// The blank rows on top.
fn pad(app: &App, area: Rect) -> usize {
    usize::from(roomy(app, area))
}

/// How wide a block is in a page `width` columns wide.
fn across(width: u16) -> u16 {
    if width < WIDE { width } else { BLOCK }
}

/// Which of the entries are in view.
struct Laid {
    /// Those that scroll.
    shown: Range<usize>,
    /// The rows they have.
    room: usize,
    /// Whether a row under them counts the others.
    counted: bool,
    /// The row that counts the quiet ones, where it's the last: it stays.
    last: Option<usize>,
}

impl Laid {
    fn of(app: &App, entries: &[Entry<'_>], area: Rect) -> Self {
        let room = usize::from(area.height).saturating_sub(pad(app, area));
        let folded = app.overview_quiet() == Quiet::Counted;
        let last = entries.len().checked_sub(1);
        let last = last.filter(|at| folded && matches!(entries[*at], Entry::Quiet(_)));
        let heights: Vec<usize> = (entries[..last.unwrap_or(entries.len())].iter())
            .map(height)
            .collect();
        let under = usize::from(last.is_some());
        let all: usize = heights.iter().sum();
        // The blank row after the last block parts it from what follows.
        let blank = last.is_none() && matches!(entries.last(), Some(Entry::Project(_)));
        if all + under <= room + usize::from(blank) {
            return Self {
                shown: 0..heights.len(),
                room,
                counted: false,
                last,
            };
        }
        let spare = room.saturating_sub(LEAST);
        let last = last.filter(|_| spare > 0);
        let counted = spare > usize::from(last.is_some());
        let room = room - usize::from(last.is_some()) - usize::from(counted);
        let at = app.overview_at().unwrap_or(0);
        let at = at.min(heights.len().saturating_sub(1));
        let top = app.spots.last_top(List::Overview);
        Self {
            shown: window(&heights, at, top, room),
            room,
            counted,
            last,
        }
    }
}

/// The rows an entry takes, a blank one after a block with them.
fn height(entry: &Entry<'_>) -> usize {
    match entry {
        Entry::Project(project) => 3 + usize::from(about(project).is_some()),
        Entry::Quiet(_) | Entry::QuietProject(_) => 1,
    }
}

/// Which entries of these `heights` show in `room` rows: from `top` on, or as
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

/// `rows` as those of the entry that's lit; its first is marked while the
/// keys are on the list.
fn lit(app: &App, t: &Theme, rows: Vec<Row>, across: u16) -> Vec<Row> {
    let marked = app.focus != Focus::Typing;
    let rows = rows.into_iter().enumerate().map(|(i, row)| {
        let row = if marked && i == 0 {
            row.marked(PICKED, t.accent)
        } else {
            row
        };
        row.fill(0, across, t.picked)
    });
    rows.collect()
}

/// How many projects are out of view, and that one of them asks you. A click
/// goes on down, and back up from the end.
fn rest(entries: &[Entry<'_>], shown: &Range<usize>, t: &Theme) -> Option<Row> {
    let hidden = |part: &[Entry<'_>]| {
        let projects = part.iter().filter_map(|entry| match entry {
            Entry::Project(project) | Entry::QuietProject(project) => Some(project.waits),
            Entry::Quiet(_) => None,
        });
        let waits: Vec<bool> = projects.collect();
        (waits.len(), waits.contains(&true))
    };
    let (above, above_asks) = hidden(&entries[..shown.start]);
    let (below, below_asks) = hidden(&entries[shown.end..]);
    if above + below == 0 {
        return None;
    }
    let mut spans = vec![Span::styled(left_out(above, below), t.muted)];
    if above_asks || below_asks {
        spans.extend([Span::raw("   "), Span::styled("asks you", t.accent)]);
    }
    let page = shown.len().max(1).cast_signed();
    let page = if below > 0 { page } else { -page };
    Some(Row::new(MARGIN, spans).on(Target::More(page)))
}

/// The rows of `entry` in a page `width` columns wide.
fn entry_rows(app: &App, t: &Theme, entry: &Entry<'_>, width: u16) -> Vec<Row> {
    let room = usize::from(across(width).saturating_sub(MARGIN * 2));
    let rows = match entry {
        Entry::Project(project) => block(app, t, project, width, room),
        Entry::Quiet(count) => vec![Row::text(MARGIN, format!("{count} quiet"), t.muted)],
        Entry::QuietProject(project) => {
            let used = used_on(project).map(|day| Span::styled(day, t.muted));
            let right = Vec::from_iter(used);
            let name = tail_cut(&clean(&project.name), left_of(&right, room));
            vec![Row::new(
                MARGIN,
                apart(vec![Span::styled(name, t.text)], right, room),
            )]
        }
    };
    let rows = rows.into_iter();
    rows.map(|row| row.on(Listed::Overview(entry.lit())))
        .collect()
}

/// A project: its name and that it asks you, what it's about if that's
/// written down, and its cards with who's at work on them.
fn block(app: &App, t: &Theme, project: &ProjectInfo, width: u16, room: usize) -> Vec<Row> {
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
    rows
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
/// don't fit, what stands at the right says less, down to one bot, and then
/// the last columns go; in a narrow terminal the cards keep their room.
fn facts(app: &App, t: &Theme, project: &ProjectInfo, width: u16, room: usize) -> Row {
    let counts = counts(app, project);
    let style = if counts.is_some() { t.text } else { t.muted };
    let counts = counts.unwrap_or_else(|| vec!["no cards yet".into()]);
    let said = |many: usize| counts[..many].join(" · ");
    let mut many = counts.len();
    let mut rights = rights(app, t, project, width);
    let fits = |many: usize, right: &Right| wide(&said(many)) <= left_of(&right.spans, room);
    let whole = rights.iter().position(|right| fits(many, right));
    let right = match whole {
        Some(at) => rights.swap_remove(at),
        None if width < NARROW => Right::default(),
        None => rights.pop().unwrap_or_default(),
    };
    while many > 0 && !fits(many, &right) {
        many -= 1;
    }
    let left = vec![Span::styled(said(many), style)];
    let row = Row::new(MARGIN, apart(left, right.spans, room));
    let bots = right.bots.iter();
    bots.fold(row, |row, bot| row.saying_work_of(bot))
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

/// What can stand at the right edge of a project's last row.
#[derive(Default)]
struct Right {
    spans: Spans,
    /// The bots it says the work of.
    bots: Vec<String>,
}

/// What stands there, the most first and then what's left as there's less
/// room for it.
fn rights(app: &App, t: &Theme, project: &ProjectInfo, width: u16) -> Vec<Right> {
    let is_wide = width >= WIDE;
    let when = last_used(project).filter(|_| is_wide);
    let when = when.map(|when| Span::styled(when, t.muted));
    let dot = || Span::styled(" · ", t.muted);
    let at_work = at_work(app, project);
    // Half of the row at most, so that a long name leaves the cards some.
    let most = usize::from(width) / 2;
    let most_bots = if is_wide { at_work.len() } else { 1 };
    let of = |many: usize| {
        let its = &at_work[..many.min(at_work.len())];
        let mut spans = Vec::new();
        for (bot, card) in its {
            if !spans.is_empty() {
                spans.push(dot());
            }
            spans.extend(on_card(app, t, bot, *card, most));
        }
        Right {
            spans,
            bots: its.iter().map(|(bot, _)| bot.id.clone()).collect(),
        }
    };
    let mut rights: Vec<Right> = if !at_work.is_empty() {
        (1..=most_bots).rev().map(of).collect()
    } else if has_bots(app, project) {
        vec![Right::default()]
    } else {
        vec![Right {
            spans: vec![Span::styled("no bot yet", t.muted)],
            bots: Vec::new(),
        }]
    };
    if let Some(when) = when {
        let mut first = Right {
            spans: rights[0].spans.clone(),
            bots: rights[0].bots.clone(),
        };
        if !first.spans.is_empty() {
            first.spans.push(dot());
        }
        first.spans.push(when);
        rights.insert(0, first);
    }
    rights
}

/// `✢ developer on #61` in `most` columns: the name is cut, never the card.
/// The spark turns while the bot works, and is still while it asks you.
fn on_card(app: &App, t: &Theme, bot: &BotInfo, card: u64, most: usize) -> Spans {
    let card = format!("#{card}");
    let taken = wide("✢  on ") + wide(&card);
    let name = tail_cut(&app.shown_as(&bot.id), most.saturating_sub(taken));
    let spark = if bot.status == BotStatus::Running {
        avatar::mark_writing(app, t, &bot.id)
    } else {
        avatar::mark(app, t, &bot.id)
    };
    vec![
        spark,
        Span::styled(format!(" {name} on "), t.muted),
        Span::styled(card, link(t)),
    ]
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

/// Whether a bot but the lead, who is in every project, is in `project`.
fn has_bots(app: &App, project: &ProjectInfo) -> bool {
    let lead = app.lead();
    project.bots.iter().any(|bot| Some(bot.as_str()) != lead)
}

/// When a project was last used: the time today, else the day.
fn last_used(project: &ProjectInfo) -> Option<String> {
    let today = day(jiff::Timestamp::now().as_millisecond());
    if project.last_at_ms > 0 && day(project.last_at_ms) == today {
        return Some(clock(project.last_at_ms));
    }
    used_on(project)
}

/// The day a project was last used.
fn used_on(project: &ProjectInfo) -> Option<String> {
    let on = day(project.last_at_ms).filter(|_| project.last_at_ms > 0)?;
    let today = day(jiff::Timestamp::now().as_millisecond())?;
    Some(day_label(on, today))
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
    let indent = " ".repeat(wide(mark));
    let lines = wrap(&text, width.saturating_sub(wide(mark)).max(1));
    let rows = lines.iter().enumerate().map(|(i, line)| {
        let before = if i == 0 { mark } else { &indent };
        Row::text(MARGIN, format!("{before}{line}"), style)
    });
    rows.collect()
}

#[cfg(test)]
mod tests;
