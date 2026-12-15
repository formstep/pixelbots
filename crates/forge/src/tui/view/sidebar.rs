//! The chat sidebar (spec §17.2, mockup `Main`): what waits on you,
//! channels, then each bot with its spark on one line and its status.

use super::Theme;
use super::avatar;
use super::rows::{Row, paint};
use super::text::tail_cut;
use crate::tui::app::{App, Focus, Screen};
use forge_proto::{BotInfo, BotStatus};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::Span;
use unicode_width::UnicodeWidthStr;

/// Blank columns left of the sidebar's text; the first holds the cursor.
const MARGIN: u16 = 2;
/// A bot's avatar and the space after it.
const AVATAR: usize = 4;

pub(super) fn sidebar(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    let width = area.width.saturating_sub(MARGIN * 2);
    let top = usize::from(area.height >= super::ROOMY);
    let rows_wanted = top + 6 + app.channels.len() + 2 * app.bots.len();
    // Two lines a bot when they all fit; else one, so every bot shows on a
    // small terminal (spec §17.4).
    let roomy = rows_wanted <= usize::from(area.height);
    let navigating = app.focus == Focus::Navigating && app.screen == Screen::Chat;
    let mut rows = vec![Row::blank(); top];
    rows.extend([waiting(app, t, width), Row::blank()]);
    rows.push(Row::text(MARGIN, "channels", t.muted));
    for (i, row) in app.sidebar_rows().iter().enumerate() {
        if i == app.channels.len() {
            rows.push(Row::blank());
            rows.push(Row::text(MARGIN, "bots", t.muted));
        }
        let open = *row == app.current;
        let cursor = navigating && open;
        let bot = row
            .strip_prefix('@')
            .and_then(|id| app.bots.iter().find(|b| b.id == id));
        let lines = match bot {
            Some(bot) if roomy => two_lines(app, bot, t, width),
            Some(bot) => vec![one_line(app, bot, t, width)],
            None => vec![vec![
                Span::styled("# ", if open { t.accent } else { t.muted }),
                Span::styled(tail_cut(row, usize::from(width).saturating_sub(2)), t.text),
            ]],
        };
        for (n, spans) in lines.into_iter().enumerate() {
            let mut all = vec![
                // The row ↑/↓ move from, while you navigate.
                Span::styled(if cursor && n == 0 { "›" } else { " " }, t.accent),
                Span::raw(" "),
            ];
            all.extend(spans);
            let mut row = Row::new(0, all);
            if open {
                row = row.fill(1, area.width.saturating_sub(2), t.selected);
            }
            rows.push(row);
        }
    }
    paint(frame, area, &rows);
}

/// `◆ waiting`, with how many things wait at the right edge.
fn waiting(app: &App, t: &Theme, width: u16) -> Row {
    let count = app.waiting();
    if count == 0 {
        return Row::text(MARGIN, "◆ waiting", t.muted);
    }
    let count = count.to_string();
    let label = "◆ waiting";
    let gap = usize::from(width).saturating_sub(label.width() + count.width());
    Row::new(
        MARGIN,
        vec![
            Span::styled("◆", t.accent),
            Span::styled(" waiting", t.strong),
            Span::raw(" ".repeat(gap.max(1))),
            Span::styled(count, t.accent),
        ],
    )
}

/// The bot's avatar and the space after it; its name follows.
fn avatar(app: &App, bot: &BotInfo, t: &Theme) -> Vec<Span<'static>> {
    let mut spans = avatar::line(app, t, &bot.id);
    spans.push(Span::raw(" "));
    spans
}

/// A bot on two lines: its avatar and name, then its status.
fn two_lines(app: &App, bot: &BotInfo, t: &Theme, width: u16) -> Vec<Vec<Span<'static>>> {
    let room = usize::from(width).saturating_sub(AVATAR);
    let (status, style) = status(bot, t);
    let mut first = avatar(app, bot, t);
    first.push(Span::styled(tail_cut(&bot.id, room), t.strong));
    vec![
        first,
        vec![
            Span::raw(" ".repeat(AVATAR)),
            Span::styled(tail_cut(&status, room), style),
        ],
    ]
}

/// A bot on one line: its avatar, its name, and its status unless idle.
fn one_line(app: &App, bot: &BotInfo, t: &Theme, width: u16) -> Vec<Span<'static>> {
    let room = usize::from(width).saturating_sub(AVATAR);
    let name = tail_cut(&bot.id, room);
    let left = room.saturating_sub(name.width() + 1);
    let (status, style) = status(bot, t);
    let mut spans = avatar(app, bot, t);
    spans.push(Span::styled(name, t.strong));
    if bot.status != BotStatus::Idle && left >= 3 {
        spans.push(Span::styled(format!(" {}", tail_cut(&status, left)), style));
    }
    spans
}

/// The statuses of spec §17.2, each a glyph and a word.
fn status(bot: &BotInfo, t: &Theme) -> (String, Style) {
    match (bot.status, bot.run) {
        (BotStatus::Running, Some(n)) => (format!("● run #{n}"), t.good),
        (BotStatus::Running, None) => ("● running".into(), t.good),
        (BotStatus::Queued, Some(n)) => (format!("● run #{n} queued"), t.muted),
        (BotStatus::Queued, None) => ("● queued".into(), t.muted),
        (BotStatus::Waiting, _) => ("◆ asking you".into(), t.accent),
        (BotStatus::Interrupted, _) => ("■ interrupted".into(), t.bad),
        (BotStatus::Idle, _) => ("idle".into(), t.muted),
    }
}
