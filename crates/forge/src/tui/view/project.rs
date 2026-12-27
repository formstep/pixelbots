//! A project's board (spec §17.2; "A project's board" in
//! docs/design/sidebar-screens.md): its cards in [`columns`] over the whole
//! page. The header has its other views; its files and what it's about are
//! [`files`]' and [`about`]'s to draw, and its chat `chat`'s.

pub(super) mod about;
mod columns;
pub(super) mod files;

pub(super) use columns::{state_now, style_of};

use super::rows::{Row, paint_targets};
use super::text::wrap_under;
use super::{MARGIN, Theme};
use crate::tui::app::{App, Connection};
use crate::tui::spots::Pane;
use forge::text::{clean, one_line};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::Span;

type Spans = Vec<Span<'static>>;

pub(super) fn project(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    app.spots.pane(area, Pane::List);
    let pad = u16::from(super::airy(app, area));
    let under = Rect {
        y: area.y + pad.min(area.height),
        height: area.height.saturating_sub(pad),
        ..area
    };
    if app.board.info.is_none() {
        let width = usize::from(area.width.saturating_sub(MARGIN * 2));
        return paint_targets(frame, &app.spots, under, &unread(app, t, width));
    }
    columns::columns(frame, app, t, under, pad.into());
}

/// Why nothing can load now, unless Forge is there or on its way.
fn cut_off(app: &App) -> Option<String> {
    match &app.connection {
        Connection::Lost => {
            Some("Forge stopped, and is starting again. The cards come back with it.".into())
        }
        Connection::AnotherVersion => {
            Some("Another version of Forge runs now. /quit, then open `forge` again.".into())
        }
        Connection::Refused(why) => Some(clean(why)),
        _ => None,
    }
}

/// What stands for the cards while there are none to show.
pub(super) fn unread(app: &App, t: &Theme, width: usize) -> Vec<Row> {
    let (mark, says, style) = match (cut_off(app), &app.board.failed) {
        (Some(why), _) => ("", why, t.muted),
        (None, Some(why)) => ("× ", format!("can't be read: {}", one_line(why)), t.bad),
        (None, None) => ("", "loading…".into(), t.muted),
    };
    let lines = wrap_under(mark, &says, width).into_iter();
    lines.map(|line| Row::text(MARGIN, line, style)).collect()
}

#[cfg(test)]
pub(super) mod tests;
