//! The header and footer every screen has (spec §17.1): navigation and what
//! waits on you above, the keys valid right now and the daemon's state below.

use super::Theme;
use crate::tui::app::{App, Connection, Screen};
use crate::tui::keys::hints;
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthStr;

pub(super) fn header_line(app: &App, t: &Theme) -> Line<'static> {
    let mut spans = vec![Span::styled(" forge ", t.strong), Span::raw("  ")];
    // The other screens arrive with their milestones; they're shown dimmed.
    for (name, screen) in [
        ("chat", Some(Screen::Chat)),
        ("board", None),
        ("files", None),
        ("git", None),
        ("runs", Some(Screen::Runs)),
    ] {
        let style = match screen {
            Some(s) if s == app.screen => t.accent,
            Some(_) => t.text,
            None => t.muted,
        };
        spans.push(Span::styled(name, style));
        spans.push(Span::styled(" · ", t.muted));
    }
    spans.pop();
    let waiting = app.waiting();
    spans.push(Span::raw("   "));
    spans.push(if waiting > 0 {
        Span::styled(format!("◆ {waiting} waiting"), t.accent)
    } else {
        Span::styled("◆ 0 waiting", t.muted)
    });
    if let Connection::Connected { factory, .. } = &app.connection {
        spans.push(Span::styled(format!("   {factory}"), t.muted));
    }
    Line::from(spans)
}

pub(super) fn footer_line(app: &App, t: &Theme, width: u16) -> Line<'static> {
    let (state, style) = match &app.connection {
        Connection::Connected { daemon, .. } => (format!("● forged {daemon}"), t.good),
        Connection::Connecting => ("○ connecting".to_string(), t.muted),
        Connection::Lost => ("× forged down · retrying".to_string(), t.bad),
    };
    // The daemon state always shows; key hints lose their last items first.
    let room = usize::from(width).saturating_sub(state.width() + 2);
    let keys = fit_hints(&hints(app), room);
    let gap = usize::from(width)
        .saturating_sub(keys.width() + state.width())
        .max(1);
    Line::from(vec![
        Span::styled(keys, t.muted),
        Span::raw(" ".repeat(gap)),
        Span::styled(state, style),
    ])
}

/// The hints (` · `-separated) that fit in `room` columns, from the left.
pub(super) fn fit_hints(hints: &str, room: usize) -> String {
    let mut out = String::from(" ");
    for (i, hint) in hints.split(" · ").enumerate() {
        let next = if i == 0 {
            hint.to_string()
        } else {
            format!(" · {hint}")
        };
        if out.width() + next.width() > room {
            break;
        }
        out.push_str(&next);
    }
    out
}
