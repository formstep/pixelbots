//! A project's files (spec §17.2, ADR 55): what its page's row says of them,
//! and their list with the lit one's text, beside it or under it. A file
//! written after its run read untrusted content has `!` before its name
//! wherever that stands, which is never cut off, and its text says why.

use super::super::files::text_rows;
use super::super::links::{linked_in, note_links};
use super::super::panes::{Listing, Panes, Shown};
use super::super::reading::{Reading, Whole};
use super::super::rows::{Row, paint_targets};
use super::super::text::{tail_cut, whole_parts, wrap, wrap_under};
use super::super::{MARGIN, Theme, inside, lit};
use super::{Spans, about::title};
use crate::tui::app::{App, Screen};
use crate::tui::details::Level;
use crate::tui::spots::{List, Listed};
use forge::columns::wide;
use forge::text::one_line;
use forge::when::day;
use forge_proto::{FileInfo, FileVersion};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::Span;

/// The list's width when the text stands beside it.
const LIST: u16 = 64;
/// The names the project's page has room to say.
const NAMED: usize = 2;
/// The rows what stands over a text leaves it, where it can say less.
const TEXT: usize = 3;
/// Before the name of a tainted file.
const MARK: &str = "! ";

/// The newest files by name, and how many more there are; none while none
/// are known.
pub(super) fn in_short(app: &App, t: &Theme, room: usize) -> Spans {
    let files = app.files_of_project();
    if files.is_empty() {
        return vec![Span::styled(
            tail_cut("× can't read the files", room),
            t.bad,
        )];
    }
    let more = |named: usize| match files.len().saturating_sub(named) {
        0 => String::new(),
        more => format!(" · {more} more"),
    };
    let width = |spans: &[Span<'_>]| spans.iter().map(Span::width).sum::<usize>();
    let all = |named: usize, longest: usize| {
        let mut spans = Vec::new();
        for (at, file) in files.iter().take(named).enumerate() {
            spans.extend((at > 0).then(|| Span::styled(" · ", t.text)));
            spans.extend(name(file, longest, t.text, t));
        }
        spans.push(Span::styled(more(named), t.text));
        spans
    };
    let whole = (1..=NAMED).rev().map(|named| all(named, usize::MAX));
    let mut fits = whole.filter(|spans| width(spans) <= room);
    fits.next()
        .unwrap_or_else(|| all(1, room.saturating_sub(wide(&more(1)))))
}

/// A file's name in at most `room` columns, with its mark if it's tainted.
pub(in crate::tui::view) fn name(file: &FileInfo, room: usize, style: Style, t: &Theme) -> Spans {
    let mark = file.newest.tainted.then(|| Span::styled(MARK, t.accent));
    let room = room.saturating_sub(mark.as_ref().map_or(0, Span::width));
    let name = Span::styled(tail_cut(&one_line(&file.name), room), style);
    mark.into_iter().chain([name]).collect()
}

pub(in crate::tui::view) fn files(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    let (head, panes) = Panes::new(app, area, 1, LIST);
    let list = if panes.side_by_side() {
        LIST
    } else {
        area.width
    };
    let head = inside(Rect {
        width: list,
        ..head
    });
    let title = title(app, t, "files", usize::from(head.width));
    paint_targets(frame, &app.spots, head, &[title]);
    if let Some(why) = app.files_unread() {
        let area = inside(panes.body);
        let says = format!("can't read the files: {}", one_line(why));
        return paint_targets(frame, &app.spots, area, &failed(&says, area, t));
    }
    let list = |width| listing(app, t, width);
    let detail = |area: Rect, shown: &Shown| {
        let Some(file) = app.lit_file() else {
            return Vec::new();
        };
        let mut rows = over_text(app, t, file, area, shown);
        let size = (
            usize::from(area.width),
            usize::from(area.height).saturating_sub(rows.len()),
        );
        rows.extend(text(app, t, file, area).rows(app.project_files.from, size, t));
        note_links(app, t, area, &rows);
        rows
    };
    panes.draw(frame, app, t, List::ProjectFiles, list, detail);
}

/// Which rows of the lit file's text show in the page's `area`.
pub(in crate::tui::view) fn reading(app: &App, area: Rect) -> Reading {
    let t = Theme::shown(app.settings.colored());
    let (_, panes) = Panes::new(app, area, 1, LIST);
    let (area, shown) = panes.detail(|width| listing(app, &t, width));
    let Some(file) = app.lit_file() else {
        return Whole::new(Vec::new(), Vec::new()).reading(0, 0);
    };
    let over = over_text(app, &t, file, area, &shown).len();
    let height = usize::from(area.height).saturating_sub(over);
    text(app, &t, file, area).reading(height, app.project_files.from)
}

/// The files, in a pane `width` wide.
fn listing(app: &App, t: &Theme, width: u16) -> Listing {
    let files = app.files_of_project();
    let is_lit = app.lit_file().map(|file| file.number);
    let mut picked = 0..0;
    let mut rows = Vec::new();
    for (at, file) in files.iter().enumerate() {
        let on = Listed::ProjectFile(file.number);
        if is_lit == Some(file.number) {
            picked = at..at + 1;
            let row = vec![line(app, file, t.strong, t, width).on(on)];
            rows.extend(lit(app, t, row, width));
        } else {
            rows.push(line(app, file, t.text, t, width).on(on));
        }
    }
    Listing {
        picked,
        starts: (0..rows.len()).collect(),
        // Files out of view are counted on the shortest terminal too.
        spare: 1,
        ..Listing::unpicked(rows)
    }
}

/// One file in the list: its name, and at the right edge who wrote it and
/// when. Who goes first where that doesn't all fit, then when, and only a
/// name too long for the row alone is cut.
fn line(app: &App, file: &FileInfo, style: Style, t: &Theme, width: u16) -> Row {
    let room = usize::from(width.saturating_sub(MARGIN * 2));
    let mut spans = name(file, room, style, t);
    let left = room.saturating_sub(spans.iter().map(Span::width).sum());
    let made = [made(app, &file.newest), when(app, &file.newest)];
    let made = made.into_iter().find(|made| wide(made) + 2 <= left);
    if let Some(made) = made {
        spans.push(Span::raw(" ".repeat(left - wide(&made))));
        spans.push(Span::styled(made, t.muted));
    }
    Row::new(MARGIN, spans)
}

fn who(app: &App, version: &FileVersion) -> String {
    let by = version.by.as_deref();
    by.map_or_else(|| "you".into(), |bot| app.shown_as(bot))
}

fn when(app: &App, version: &FileVersion) -> String {
    day(version.at_ms, app.now_ms)
}

/// `researcher · today`.
fn made(app: &App, version: &FileVersion) -> String {
    format!("{} · {}", who(app, version), when(app, version))
}

/// What stands over a file's text and stays there: what its line in the list
/// has no room for and hasn't `shown`, with details also which run wrote it,
/// and whether that had read untrusted content.
fn over_text(app: &App, t: &Theme, file: &FileInfo, area: Rect, shown: &Shown) -> Vec<Row> {
    let width = usize::from(area.width).max(1);
    // Of the text that's there: a newer version may still be on its way.
    let version = match app.file_text() {
        Some(Ok(text)) => &text.shown,
        _ => &file.newest,
    };
    let details = app.details.level(Screen::Projects) == Level::Details;

    let name = Some(one_line(&file.name)).filter(|name| !shown.says(name));
    let name = name.map(|name| wrap(&name, width)).unwrap_or_default();
    let facts = facts(app, file, version, details, shown);
    let mut lines = Vec::new();
    if !facts.is_empty() {
        lines = wrap(&facts, width);
    }
    let taint = version.tainted.then(|| {
        let says = if details {
            "Written after its run read untrusted content; a run that reads it counts as having \
             read it too"
        } else {
            "Written after its run read untrusted content"
        };
        wrap_under(MARK, says, width)
    });
    let taint = taint.unwrap_or_default();

    let all = name.len() + lines.len() + taint.len() + 1;
    if lines.len() > 1 && all + TEXT > usize::from(area.height) {
        lines = vec![whole_parts(&facts, width)];
    }
    let name = name.into_iter().map(|line| Row::text(0, line, t.strong));
    let mut rows: Vec<Row> = name.collect();
    let fact = |line: &String| Row::new(0, linked_in(app, (line, t.muted), t, width));
    rows.extend(lines.iter().map(fact));
    rows.extend(taint.into_iter().map(|line| Row::text(0, line, t.accent)));
    if !rows.is_empty() {
        rows.push(Row::blank());
    }
    rows
}

/// `researcher · yesterday · run #412 · card #61 · version 9`.
fn facts(
    app: &App,
    file: &FileInfo,
    version: &FileVersion,
    details: bool,
    shown: &Shown,
) -> String {
    let made = made(app, &file.newest);
    let mut facts = Vec::new();
    if !shown.says(&made) {
        let day = when(app, &file.newest);
        facts.push(if shown.says(&day) {
            who(app, &file.newest)
        } else {
            made
        });
    }
    if details {
        facts.extend(version.run.map(|run| format!("run #{run}")));
        facts.extend(version.card.map(|card| format!("card #{card}")));
        facts.push(format!("version {}", version.version));
    }
    facts.join(" · ")
}

/// The file's text, or what stands for it.
fn text(app: &App, t: &Theme, file: &FileInfo, area: Rect) -> Whole {
    let rows = match app.file_text() {
        None if app.says_file_loads() => vec![Row::text(0, "loading…", t.muted)],
        None => Vec::new(),
        Some(Err(why)) => failed(&format!("can't read it: {}", one_line(why)), area, t),
        Some(Ok(read)) if read.text.trim().is_empty() => {
            vec![Row::text(0, "Nothing in it.", t.muted)]
        }
        Some(Ok(read)) => {
            let width = usize::from(area.width);
            text_rows(app, Some(&file.name), &read.text, t, width)
        }
    };
    Whole::new(rows, Vec::new())
}

fn failed(why: &str, area: Rect, t: &Theme) -> Vec<Row> {
    let lines = wrap_under("× ", why, usize::from(area.width));
    let rows = lines.into_iter().map(|line| Row::text(0, line, t.bad));
    rows.collect()
}
