//! The log, a page the factory page opens (spec §10.4): every event on a line, in
//! words, newest at the bottom, the selected one on a highlighted row.

use super::rows::{Row, paint, paint_targets};
use super::text::{cell, tail_cut};
use super::{MARGIN, PICKED, Theme, inside};
use crate::tui::app::App;
use crate::tui::log::{describe, subject};
use crate::tui::spots::{List, Listed};
use forge::when::clock_seconds;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::Span;

/// The columns before what happened: the time, the event's kind, its subject.
const TIME: usize = 10;
const KIND: usize = 20;
const SUBJECT: usize = 14;

pub(super) fn log(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    let events = &app.log.events;
    if events.is_empty() {
        let empty = if !app.log.loaded {
            "Loading the log…"
        } else if app.log.search.is_empty() {
            "Nothing has happened yet."
        } else {
            "Nothing matches. esc shows everything."
        };
        paint(frame, inside(area), &[Row::text(0, empty, t.muted)]);
        return;
    }
    let height = usize::from(area.height).max(1);
    let selected = app.log.selected().unwrap_or(events.len() - 1);
    let keep = selected..selected + 1;
    let start = app.spots.top(List::Log, keep, events.len(), height);
    let end = (start + height).min(events.len());
    let width = usize::from(inside(area).width);
    // On a narrow terminal the kind's column gives way to the words.
    let kind = if width >= 80 { KIND } else { 0 };
    let room = width.saturating_sub(TIME + kind + SUBJECT);
    let leads = forge::text::LEADS_CHAT;
    let rows: Vec<Row> = events[start..end]
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let mut spans = vec![Span::styled(cell(&clock_seconds(e.ts_ms), TIME), t.muted)];
            if kind > 0 {
                spans.push(Span::styled(cell(&e.kind, kind), t.muted));
            }
            spans.push(Span::styled(cell(&subject(e, leads), SUBJECT), t.muted));
            spans.push(Span::styled(tail_cut(&describe(e, leads), room), t.text));
            let row = Row::new(MARGIN, spans).on(Listed::Event(e.seq));
            if start + i == selected {
                row.marked(PICKED, t.accent).fill(0, area.width, t.picked)
            } else {
                row
            }
        })
        .collect();
    paint_targets(frame, &app.spots, area, &rows);
}
