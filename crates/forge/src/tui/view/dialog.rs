//! What Forge asks over the page (`tui::dialog`), in a box: the question,
//! what comes of it, and the keys that answer. The page stays around it,
//! so you see what it's about.

use super::field::Shown;
use super::rows::{Row, paint};
use super::text::wrap;
use super::{MARGIN, Theme};
use crate::tui::app::App;
use crate::tui::dialog::{Dialog, Warning};
use crate::tui::spots::{Pane, Target};
use forge::text::clean;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::Span;
use ratatui::widgets::Clear;

/// The widest the box gets.
const WIDE: u16 = 66;
/// Blank columns inside the box, left and right.
const PAD: u16 = 3;

pub(super) fn dialog(frame: &mut Frame<'_>, app: &App, dialog: &Dialog, t: &Theme, body: Rect) {
    let width = body.width.saturating_sub(MARGIN * 2).min(WIDE);
    let inner = usize::from(width.saturating_sub(PAD * 2)).max(1);
    let shown = match dialog {
        Dialog::Warning(warning) => Shown::from(self::warning(warning, t, inner)),
    };
    // Without color there's no panel to see its edges by.
    let edge = if t.panel.bg.is_some() {
        Row::blank()
    } else {
        Row::text(0, "─".repeat(usize::from(width)), t.rule)
    };
    let mut rows = vec![edge.clone()];
    rows.extend(shown.rows);
    rows.push(edge);
    let height = u16::try_from(rows.len())
        .unwrap_or(u16::MAX)
        .min(body.height);
    let area = Rect {
        x: body.x + (body.width - width) / 2,
        y: body.y + (body.height - height) / 3,
        width,
        height,
    };
    frame.render_widget(Clear, area);
    frame.buffer_mut().set_style(area, t.canvas.patch(t.panel));
    paint(frame, area, &rows);
    app.spots.note(body, Target::Covered);
    app.spots.pane(area, Pane::Text);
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
