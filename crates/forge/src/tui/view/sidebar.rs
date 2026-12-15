//! The chat sidebar (spec §17.2): channels, then each bot with a one-line
//! avatar and its status.

use super::Theme;
use crate::tui::app::{App, Focus, Screen};
use forge_proto::{BotInfo, BotStatus};
use ratatui::text::{Line, Span};

pub(super) fn sidebar(app: &App, t: &Theme) -> Vec<Line<'static>> {
    let browsing = app.focus == Focus::Browsing && app.screen == Screen::Chat;
    let mut lines = vec![Line::styled(" channels", t.muted)];
    let rows = app.sidebar_rows();
    for (i, row) in rows.iter().enumerate() {
        if i == app.channels.len() {
            lines.push(Line::raw(""));
            lines.push(Line::styled(" bots", t.muted));
        }
        let open = *row == app.current;
        let style = if browsing && i == app.sidebar {
            t.selected
        } else if open {
            t.strong
        } else {
            t.text
        };
        let marker = if open { "▌" } else { " " };
        let line = match row
            .strip_prefix('@')
            .and_then(|id| app.bots.iter().find(|b| b.id == id))
        {
            Some(bot) => bot_row(bot, marker, style, t),
            None => Line::from(vec![
                Span::styled(marker, t.accent),
                Span::styled(format!("# {row}"), style),
            ]),
        };
        lines.push(line);
    }
    lines
}

pub(super) fn bot_row(
    bot: &BotInfo,
    marker: &str,
    style: ratatui::style::Style,
    t: &Theme,
) -> Line<'static> {
    // The statuses of spec §17.2, each a glyph and a word.
    let (status, status_style) = match (bot.status, bot.run) {
        (BotStatus::Running | BotStatus::Queued, Some(n)) => (format!("● run #{n}"), t.accent),
        (BotStatus::Waiting, _) => ("◆ asking you".to_string(), t.accent),
        (BotStatus::Interrupted, _) => ("■ interrupted".to_string(), t.bad),
        _ => (String::new(), t.muted),
    };
    Line::from(vec![
        Span::styled(marker.to_string(), t.accent),
        Span::styled(format!("{:<4}", short_avatar(&bot.avatar)), t.muted),
        Span::styled(bot.id.clone(), style),
        Span::raw(" "),
        Span::styled(status, status_style),
    ])
}

/// One line of a bot's avatar for the sidebar (spec §17.4): its middle line.
pub(super) fn short_avatar(avatar: &str) -> String {
    let lines: Vec<&str> = avatar
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    lines
        .get(lines.len() / 2)
        .copied()
        .unwrap_or("·")
        .chars()
        .take(3)
        .collect()
}
