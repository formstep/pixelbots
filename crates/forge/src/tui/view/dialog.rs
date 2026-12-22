//! What Forge asks over the page (`tui::dialog`), in a box: the question,
//! what comes of it, and the keys that answer. It stands in the chat's
//! pane, or across the page, so you see what it's about.

mod form;

use super::field::At;
use super::rows::{Row, paint_targets};
use super::text::{tail_cut, wrap};
use super::{MARGIN, Theme, chat};
use crate::tui::app::{App, Screen};
use crate::tui::dialog::form::Form;
use crate::tui::dialog::{Dialog, Warning};
use crate::tui::spots::{List, Pane, Target};
use forge::columns::wide;
use forge::text::clean;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::Span;
use ratatui::widgets::Clear;
use std::ops::Range;

/// The widest the box gets.
const WIDE: u16 = 72;
/// The least the chat's pane needs to hold it; in a narrower one it's
/// drawn across the page.
const PANE: u16 = 66;
/// Blank columns inside the box, left and right. A mark hangs in them.
const PAD: u16 = 3;
/// The rows above the box, where there's room.
const ABOVE: u16 = 3;
/// The mark of a warning, where a form has the one of its line.
const WARNS: &str = " !";
/// The columns of `goes` and `stays`, with the blanks after them.
const PART: usize = 7;
/// The columns of a warning's keys, with the blanks after them.
const KEY: usize = 16;

/// What's in the box, from the top.
#[derive(Default)]
struct Boxed {
    /// What stays in view while the rest scrolls: a form's title.
    head: Vec<Row>,
    rows: Vec<Row>,
    /// What stays in view under it: a form's last line.
    foot: Vec<Row>,
    /// The rows it may still grow by: with them kept free under it, it
    /// doesn't move up then.
    grows: usize,
    /// Where in `rows` you write.
    cursor: Option<At>,
    /// Those of `rows` to keep in view when there's no room for all.
    keep: Range<usize>,
}

/// How wide the box is across `across`, and what's in it.
fn widths(across: Rect) -> (u16, usize) {
    let width = across.width.saturating_sub(MARGIN * 2).min(WIDE);
    (width, usize::from(width.saturating_sub(PAD * 2)).max(1))
}

/// The columns the text of a field of `form` has, with the page `body`
/// under it.
pub(super) fn form_width(app: &App, form: &Form, body: Rect) -> usize {
    let (_, inner) = widths(stands_in(app, body));
    self::form::field_width(form, inner)
}

pub(super) fn dialog(frame: &mut Frame<'_>, app: &App, dialog: &Dialog, t: &Theme, body: Rect) {
    let across = stands_in(app, body);
    let (width, inner) = widths(across);
    // Its first and last rows are blank.
    let room = usize::from(body.height.saturating_sub(2));
    let boxed = match dialog {
        Dialog::Warning(warning) => self::warning(warning, t, inner),
        Dialog::Form(form) => self::form::form(app, form, t, [inner, room]),
    };
    let held = boxed.head.len() + boxed.foot.len();
    let window = room.saturating_sub(held);
    let len = boxed.rows.len();
    let top = app.spots.top(List::Form, boxed.keep, len, window);
    let below = len.saturating_sub(top + window);
    let height = u16::try_from(held + len.min(window) + 2).unwrap_or(u16::MAX);
    let free = usize::from(body.height).saturating_sub(usize::from(height) + boxed.grows);
    let area = Rect {
        x: across.x + (across.width - width) / 2,
        y: body.y + u16::try_from(free).unwrap_or(ABOVE).min(ABOVE),
        width,
        height: height.min(body.height),
    };
    // Beside the box, the page would be a few stray letters.
    let across = Rect {
        y: area.y,
        height: area.height,
        ..across
    };
    frame.render_widget(Clear, across);
    frame.buffer_mut().set_style(across, t.canvas);
    frame.buffer_mut().set_style(area, t.panel);
    app.spots.note(body, Target::Covered);
    app.spots.pane(area, Pane::Text);
    let mut rows = vec![edge(t, width, "↑", top)];
    if let Some(at) = boxed
        .cursor
        .filter(|at| (top..top + window).contains(&at.row))
    {
        let row = rows.len() + boxed.head.len() + at.row - top;
        At { row, ..at }.put(frame, area);
    }
    rows.extend(boxed.head);
    rows.extend(boxed.rows.into_iter().skip(top).take(window));
    rows.extend(boxed.foot);
    rows.push(edge(t, width, "↓", below));
    paint_targets(frame, &app.spots, area, &rows);
}

/// What of the page `body` the box is centered in: the chat's pane, beside
/// a sidebar that stays whole, if that's wide enough.
fn stands_in(app: &App, body: Rect) -> Rect {
    if app.screen != Screen::Chat || app.nothing_to_show() {
        return body;
    }
    let [_, _, pane] = chat::panes(app, body);
    if pane.width >= PANE { pane } else { body }
}

/// The box's first or last row: blank, or how many rows are out of view
/// `past` it. Without color there's no panel to see its edges by.
fn edge(t: &Theme, width: u16, past: &str, more: usize) -> Row {
    let rule = |from: usize| "─".repeat(usize::from(width).saturating_sub(from));
    let more = (more > 0).then(|| format!("{past} {more} more"));
    match (more, t.panel.bg) {
        (None, Some(_)) => Row::blank(),
        (None, None) => Row::text(0, rule(0), t.rule),
        (Some(more), Some(_)) => Row::text(PAD, more, t.muted),
        (Some(more), None) => {
            let before = "─".repeat(PAD.into());
            let after = rule(wide(&before) + wide(&more) + 2);
            let spans = [
                (before, t.rule),
                (format!(" {more} "), t.muted),
                (after, t.rule),
            ];
            Row::new(
                0,
                spans.map(|(text, style)| Span::styled(text, style)).into(),
            )
        }
    }
}

/// The question, what goes and what stays, and the two answers.
fn warning(warning: &Warning, t: &Theme, width: usize) -> Boxed {
    let asks = wrap(&clean(&warning.asks), width).into_iter().enumerate();
    let asks = asks.map(|(i, line)| {
        let row = Row::text(PAD, line, t.strong);
        if i == 0 {
            row.marked(WARNS, t.bad)
        } else {
            row
        }
    });
    let part = |name: &'static str, says: &str| {
        let lines = wrap(&clean(says), width.saturating_sub(PART).max(1));
        let lines = lines.into_iter().enumerate().map(move |(i, line)| {
            let name = if i == 0 { name } else { "" };
            let name = Span::styled(format!("{name:<PART$}"), t.muted);
            Row::new(PAD, vec![name, Span::styled(line, t.text)])
        });
        lines.collect::<Vec<_>>()
    };
    let answer = |key: &str, does: &str, style| {
        let key = Span::styled(format!("{key:<KEY$}"), style);
        let does = tail_cut(&clean(does), width.saturating_sub(KEY));
        Row::new(PAD, vec![key, Span::styled(does, t.text)])
    };
    let mut rows: Vec<Row> = asks.collect();
    rows.push(Row::blank());
    rows.extend(part("goes", &warning.goes));
    rows.extend(part("stays", &warning.stays));
    rows.push(Row::blank());
    rows.push(answer("y", &warning.act, t.bad));
    rows.push(answer("any other key", "keep it", t.muted));
    Boxed {
        rows,
        ..Boxed::default()
    }
}
