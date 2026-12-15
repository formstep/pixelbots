//! The chat screen (spec §17.2): the sidebar, the open channel's messages
//! with replies being written, an ask in place, and the composer.

use super::Theme;
use super::ask::card_lines;
use super::sidebar::{short_avatar, sidebar};
use super::text::{clock, tail, wrap};
use crate::tui::app::{App, Author, Entry, Focus, Stream};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use unicode_width::UnicodeWidthStr;

const SIDEBAR_WIDTH: u16 = 30;

pub(super) fn chat(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    let [side, _, main] = Layout::horizontal([
        Constraint::Length(SIDEBAR_WIDTH),
        Constraint::Length(1),
        Constraint::Min(20),
    ])
    .areas(area);
    frame.render_widget(Paragraph::new(sidebar(app, t)), side);

    let card = app
        .card()
        .map(|a| card_lines(app, a, t, main.width))
        .unwrap_or_default();
    let card_height = u16::try_from(card.len()).unwrap_or(0);
    let confirm_height = u16::from(app.composer.runs().is_some());
    let [messages, card_area, confirm, composer] = Layout::vertical([
        Constraint::Min(1),
        Constraint::Length(card_height),
        Constraint::Length(confirm_height),
        Constraint::Length(1),
    ])
    .areas(main);
    if !card.is_empty() {
        frame.render_widget(Paragraph::new(card), card_area);
    }
    let lines = message_lines(app, t, messages.width);
    let height = usize::from(messages.height);
    let end = lines
        .len()
        .saturating_sub(app.scroll.min(lines.len().saturating_sub(height)));
    let start = end.saturating_sub(height);
    frame.render_widget(Paragraph::new(lines[start..end].to_vec()), messages);

    if let Some(runs) = app.composer.runs() {
        let who: Vec<String> = runs
            .iter()
            .map(|r| match &r.model {
                Some(model) => format!("{} ({model})", r.bot),
                None => r.bot.clone(),
            })
            .collect();
        let line = Line::from(vec![
            Span::styled("starts ", t.muted),
            Span::styled(who.join(", "), t.accent),
            Span::styled(" · ⏎ start · esc edit", t.muted),
        ]);
        frame.render_widget(Paragraph::new(line), confirm);
    }

    let prompt = if app.focus == Focus::Typing {
        "› "
    } else {
        "  "
    };
    let place = if app.current.starts_with('@') {
        app.current.clone()
    } else {
        format!("#{}", app.current)
    };
    let shown = if app.composer.is_empty() && app.focus == Focus::Typing {
        Span::styled(format!("message {place}"), t.muted)
    } else {
        Span::styled(
            tail(
                app.composer.text(),
                usize::from(composer.width).saturating_sub(3),
            ),
            t.text,
        )
    };
    frame.render_widget(
        Paragraph::new(Line::from(vec![Span::styled(prompt, t.accent), shown])),
        composer,
    );
    if app.focus == Focus::Typing {
        let typed = tail(
            app.composer.text(),
            usize::from(composer.width).saturating_sub(3),
        )
        .width();
        let x = composer.x + 2 + u16::try_from(typed).unwrap_or(u16::MAX);
        frame.set_cursor_position((x.min(composer.right().saturating_sub(1)), composer.y));
    }
}

pub(super) fn message_lines(app: &App, t: &Theme, width: u16) -> Vec<Line<'static>> {
    let width = usize::from(width).saturating_sub(2).max(10);
    let mut lines = Vec::new();
    if app.entries().is_empty() && app.streams_here().next().is_none() {
        lines.push(Line::styled(
            "  Nothing here yet. Write a message; @bot asks a bot.",
            t.muted,
        ));
    }
    for e in app.entries() {
        lines.push(entry_header(e, app, t));
        let body = if e.kind == Author::Local {
            t.muted
        } else {
            t.text
        };
        lines.extend(
            wrap(&e.text, width)
                .into_iter()
                .map(|l| Line::styled(format!("  {l}"), body)),
        );
        lines.push(Line::raw(""));
    }
    for s in app.streams_here() {
        lines.push(stream_header(s, app, t));
        let text = format!("{}▍", s.text);
        lines.extend(
            wrap(&text, width)
                .into_iter()
                .map(|l| Line::styled(format!("  {l}"), t.text)),
        );
        lines.push(Line::raw(""));
    }
    lines
}

pub(super) fn entry_header(e: &Entry, app: &App, t: &Theme) -> Line<'static> {
    let (avatar, name_style) = match e.kind {
        Author::You => ("›".to_string(), t.accent),
        Author::Shell => ("$".to_string(), t.accent),
        Author::Forge | Author::Local => ("f".to_string(), t.muted),
        Author::Bot => (avatar_of(app, &e.author), t.strong),
    };
    let mut spans = vec![
        Span::styled(format!("{avatar:<4}"), t.muted),
        Span::styled(e.author.clone(), name_style),
        Span::styled(format!("  {}", clock(e.ts_ms)), t.muted),
    ];
    if e.hidden {
        spans.push(Span::styled("  hidden from bots · s shares", t.muted));
    }
    Line::from(spans)
}

pub(super) fn stream_header(s: &Stream, app: &App, t: &Theme) -> Line<'static> {
    Line::from(vec![
        Span::styled(format!("{:<4}", avatar_of(app, &s.bot)), t.muted),
        Span::styled(s.bot.clone(), t.strong),
        Span::styled(format!("  ● writing · run #{}", s.run), t.accent),
    ])
}

pub(super) fn avatar_of(app: &App, bot: &str) -> String {
    app.bots
        .iter()
        .find(|b| b.id == bot)
        .map_or_else(|| "·".to_string(), |b| short_avatar(&b.avatar))
}
