//! The chat sidebar (spec §17.2, mockup `Main`): what waits on you,
//! channels, then each bot with its spark and, unless it's idle, what
//! it's doing in words, with its run's number when the chat shows its
//! details. The spark's shape is the status's glyph, so the words don't
//! repeat one.

use super::Theme;
use super::avatar;
use super::rows::{Row, paint};
use super::text::tail_cut;
use crate::tui::app::{App, Focus, Screen};
use forge::columns::wide;
use forge_proto::{BotInfo, BotStatus};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::Span;

/// Blank columns left of the sidebar's text; the first holds the cursor.
const MARGIN: u16 = 2;
/// A bot's avatar and the space after it.
const AVATAR: usize = 4;

pub(super) fn sidebar(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    let width = area.width.saturating_sub(MARGIN * 2);
    let top = usize::from(area.height >= super::ROOMY);
    let busy = app.bots.iter().filter(|b| b.status != BotStatus::Idle);
    let rows_wanted = top + 6 + app.channels.len() + app.bots.len() + busy.count();
    // A second line for what a bot is doing when they all fit; else it
    // goes beside the name, so every bot shows on a small terminal (spec
    // §17.4).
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
        // While Waiting is open, it is what's open.
        let open = *row == app.current && app.screen != Screen::Waiting;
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

/// `◆ waiting`, with how many things wait at the right edge; marked and
/// filled like an open channel while Waiting is open.
fn waiting(app: &App, t: &Theme, width: u16) -> Row {
    let open = app.screen == Screen::Waiting;
    let count = app.waiting();
    let mut spans = vec![
        Span::styled(if open { "›" } else { " " }, t.accent),
        Span::raw(" "),
    ];
    if count == 0 {
        spans.push(Span::styled("◆ waiting", t.muted));
    } else {
        let count = count.to_string();
        let label = "◆ waiting";
        let gap = usize::from(width).saturating_sub(wide(label) + wide(&count));
        spans.extend([
            Span::styled("◆", t.accent),
            Span::styled(" waiting", t.strong),
            Span::raw(" ".repeat(gap.max(1))),
            Span::styled(count, t.accent),
        ]);
    }
    let row = Row::new(0, spans);
    if open {
        row.fill(1, width.saturating_add(MARGIN), t.selected)
    } else {
        row
    }
}

/// The bot's avatar and the space after it; its name follows.
fn avatar(app: &App, bot: &BotInfo, t: &Theme) -> Vec<Span<'static>> {
    let mut spans = avatar::line(app, t, &bot.id);
    spans.push(Span::raw(" "));
    spans
}

/// A bot with room: its avatar and name, then what it's doing on a line
/// of its own. An idle bot is its name alone; its still spark says so.
fn two_lines(app: &App, bot: &BotInfo, t: &Theme, width: u16) -> Vec<Vec<Span<'static>>> {
    let room = usize::from(width).saturating_sub(AVATAR);
    let mut first = avatar(app, bot, t);
    first.push(Span::styled(tail_cut(&bot.id, room), t.strong));
    let Some((status, style)) = status(app, bot, t) else {
        return vec![first];
    };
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
    let left = room.saturating_sub(wide(&name) + 1);
    let mut spans = avatar(app, bot, t);
    spans.push(Span::styled(name, t.strong));
    if let Some((status, style)) = status(app, bot, t)
        && left >= 3
    {
        spans.push(Span::styled(format!(" {}", tail_cut(&status, left)), style));
    }
    spans
}

/// What a bot is doing, in words (spec §17.2), then the notes waiting for
/// it (` · 1 note`); the glyph that goes with them is its avatar's shape.
/// Nothing for an idle bot with no notes.
fn status(app: &App, bot: &BotInfo, t: &Theme) -> Option<(String, Style)> {
    let notes = match bot.notes {
        0 => None,
        1 => Some("1 note".to_string()),
        n => Some(format!("{n} notes")),
    };
    match (doing(app, bot, t), notes) {
        (Some((words, style)), Some(notes)) => Some((format!("{words} · {notes}"), style)),
        (None, Some(notes)) => Some((notes, t.muted)),
        (doing, None) => doing,
    }
}

/// What a bot is doing, in words. Nothing for an idle bot. Its run's
/// number shows with the chat's details on (spec §17.1).
fn doing(app: &App, bot: &BotInfo, t: &Theme) -> Option<(String, Style)> {
    let run = bot.run.filter(|_| app.details.shows(Screen::Chat));
    let words = match (bot.status, run) {
        (BotStatus::Running, Some(n)) => format!("run #{n}"),
        (BotStatus::Running, None) => "working".into(),
        (BotStatus::Queued, Some(n)) => format!("run #{n} queued"),
        (BotStatus::Queued, None) => "queued".into(),
        (BotStatus::Waiting, _) => "asking you".into(),
        (BotStatus::Interrupted, _) => "interrupted".into(),
        (BotStatus::Idle, _) => return None,
    };
    Some((words, t.tone(forge::glyphs::bot(bot.status).tone)))
}
