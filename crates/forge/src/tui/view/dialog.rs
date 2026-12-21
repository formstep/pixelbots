//! What Forge asks over the page (`tui::dialog`), in a box: the question,
//! what comes of it, and the keys that answer. The page stays around it,
//! so you see what it's about.

mod form;

use super::field::At;
use super::rows::{Row, paint_targets};
use super::text::wrap;
use super::{MARGIN, Theme};
use crate::tui::app::App;
use crate::tui::dialog::{Dialog, Warning};
use crate::tui::spots::{List, Pane, Target};
use forge::text::clean;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::Span;
use ratatui::widgets::Clear;
use std::ops::Range;

/// The widest the box gets.
const WIDE: u16 = 72;
/// Blank columns inside the box, left and right.
const PAD: u16 = 3;
/// The rows above the box, where there's room.
const ABOVE: u16 = 3;

/// With fewer columns of the page than this at its sides, they're blank:
/// too few to read, they'd only be stray letters.
const BESIDE: u16 = 12;

/// What's in the box.
#[derive(Default)]
struct Boxed {
    rows: Vec<Row>,
    cursor: Option<At>,
    /// The rows to keep in view when there's no room for all.
    keep: Range<usize>,
}

pub(super) fn dialog(frame: &mut Frame<'_>, app: &App, dialog: &Dialog, t: &Theme, body: Rect) {
    let width = body.width.saturating_sub(MARGIN * 2).min(WIDE);
    let inner = usize::from(width.saturating_sub(PAD * 2)).max(1);
    let boxed = match dialog {
        Dialog::Warning(warning) => Boxed {
            rows: self::warning(warning, t, inner),
            ..Boxed::default()
        },
        Dialog::Form(form) => self::form::form(app, form, t, inner),
    };
    let room = usize::from(body.height.saturating_sub(2));
    let len = boxed.rows.len();
    let top = app.spots.top(List::Form, boxed.keep, len, room);
    let below = len.saturating_sub(top + room);
    let height = u16::try_from(len.min(room) + 2).unwrap_or(u16::MAX);
    let area = Rect {
        x: body.x + (body.width - width) / 2,
        y: body.y + (body.height - height.min(body.height)).min(ABOVE),
        width,
        height: height.min(body.height),
    };
    let beside = area.x - body.x;
    if beside < BESIDE {
        let across = Rect {
            x: body.x,
            width: body.width,
            ..area
        };
        frame.render_widget(Clear, across);
        frame.buffer_mut().set_style(across, t.canvas);
    }
    frame.render_widget(Clear, area);
    frame.buffer_mut().set_style(area, t.canvas.patch(t.panel));
    app.spots.note(body, Target::Covered);
    app.spots.pane(area, Pane::Text);
    let shown = boxed.rows.into_iter().skip(top).take(room);
    let mut rows = vec![edge(t, width, "↑", top)];
    rows.extend(shown);
    rows.push(edge(t, width, "↓", below));
    paint_targets(frame, &app.spots, area, &rows);
    if let Some(at) = boxed
        .cursor
        .filter(|at| (top..top + room).contains(&at.row))
    {
        let row = at.row - top + 1;
        At { row, ..at }.put(frame, area);
    }
}

/// The box's first or last row: blank, or how many rows are out of view
/// `past` it. Without color there's no panel to see its edges by.
fn edge(t: &Theme, width: u16, past: &str, more: usize) -> Row {
    match (more, t.panel.bg) {
        (0, Some(_)) => Row::blank(),
        (0, None) => Row::text(0, "─".repeat(usize::from(width)), t.rule),
        _ => Row::text(PAD, format!("{past} {more} more"), t.muted),
    }
}

/// `asks` in bold, what's lost and what stays, and the two answers.
fn warning(warning: &Warning, t: &Theme, width: usize) -> Vec<Row> {
    let said = |text: &str, style| {
        let lines = wrap(&clean(text), width).into_iter();
        lines
            .map(|line| Row::text(PAD, line, style))
            .collect::<Vec<_>>()
    };
    let answer = |key: &str, does: &str, style| {
        let key = Span::styled(format!("{key:<16}"), style);
        Row::new(PAD, vec![key, Span::styled(does.to_string(), t.text)])
    };
    let mut rows = said(&warning.asks, t.strong);
    rows.push(Row::blank());
    rows.extend(said(&warning.says, t.muted));
    rows.push(Row::blank());
    rows.push(answer("y", warning.does, t.bad));
    rows.push(answer("any other key", "keep it", t.muted));
    rows
}
