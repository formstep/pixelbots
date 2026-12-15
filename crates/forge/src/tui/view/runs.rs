//! The Runs screen (spec §10.4): its tabs, the list of runs and the log.

use super::Theme;
use super::text::{cell, clock_seconds, tail_cut};
use crate::tui::app::{App, RunsTab};
use forge_proto::{RunStatus, RunSummary};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

/// The Runs screen: its tabs, then the open one (spec §10.4).
pub(super) fn runs(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    let [tabs, body] = Layout::vertical([Constraint::Length(2), Constraint::Min(1)]).areas(area);
    let tab = |name: &'static str, on: bool| {
        Span::styled(format!(" {name} "), if on { t.selected } else { t.muted })
    };
    let mut line = vec![
        tab("runs", app.runs_tab == RunsTab::Runs),
        Span::styled("·", t.muted),
        tab("log", app.runs_tab == RunsTab::Log),
    ];
    if app.runs_tab == RunsTab::Log {
        match (&app.log.typing, app.log.search.as_str()) {
            (Some(typed), _) => line.push(Span::styled(format!("   find: {typed}▍"), t.accent)),
            (None, "") => {}
            (None, search) => line.push(Span::styled(format!("   find: {search}"), t.muted)),
        }
    }
    frame.render_widget(Paragraph::new(Line::from(line)), tabs);
    match app.runs_tab {
        RunsTab::Runs => run_list(frame, app, t, body),
        RunsTab::Log => log(frame, app, t, body),
    }
}

/// The log tab: newest at the bottom, the selected event highlighted.
pub(super) fn log(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    let events = &app.log.events;
    if events.is_empty() {
        let empty = if !app.log.loaded {
            "  Loading the log…"
        } else if app.log.search.is_empty() {
            "  Nothing has happened yet."
        } else {
            "  Nothing matches. esc shows everything."
        };
        frame.render_widget(Paragraph::new(Line::styled(empty, t.muted)), area);
        return;
    }
    let height = usize::from(area.height).max(1);
    let selected = app.log.selected().unwrap_or(events.len() - 1);
    // The window ends at the selection, or at the newest when it fits.
    let end = (selected + 1).max(height.min(events.len()));
    let start = end.saturating_sub(height);
    let width = usize::from(area.width);
    let lines: Vec<Line<'static>> = events[start..end]
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let picked = start + i == selected;
            let what = crate::tui::log::describe(e);
            let room = width.saturating_sub(10 + 20 + 16);
            Line::from(vec![
                Span::styled(
                    format!(" {:<9}", clock_seconds(e.ts_ms)),
                    if picked { t.selected } else { t.muted },
                ),
                Span::styled(cell(&e.kind, 20), t.accent),
                Span::styled(cell(&e.subject, 16), t.muted),
                Span::styled(tail_cut(&what, room), t.text),
            ])
        })
        .collect();
    frame.render_widget(Paragraph::new(lines), area);
}

pub(super) fn run_list(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    let mut lines = vec![Line::styled(
        format!(
            " {:<6}{:<15}{:<17}{:<15}{}",
            "run", "status", "bot", "where", "tokens"
        ),
        t.muted,
    )];
    if app.runs.is_empty() {
        lines.push(Line::styled(
            "  No runs yet. Ask a bot something in chat (g c).",
            t.muted,
        ));
    }
    for (i, r) in app.runs.iter().enumerate() {
        lines.push(run_line(r, i == app.run_cursor, t));
    }
    let height = usize::from(area.height);
    let start = (app.run_cursor + 2).saturating_sub(height);
    frame.render_widget(
        Paragraph::new(lines[start.min(lines.len())..].to_vec()),
        area,
    );
}

pub(super) fn run_line(r: &RunSummary, selected: bool, t: &Theme) -> Line<'static> {
    let glyph = forge::glyphs::run(r.status);
    let style = match r.status {
        RunStatus::Running | RunStatus::Queued | RunStatus::Waiting => t.accent,
        RunStatus::Completed => t.good,
        RunStatus::Interrupted | RunStatus::Suspended | RunStatus::Failed => t.bad,
        RunStatus::Proposed | RunStatus::Cancelled | RunStatus::Rejected => t.muted,
    };
    let place = if r.channel.starts_with('@') {
        r.channel.clone()
    } else {
        format!("#{}", r.channel)
    };
    let row = t.text;
    let mut spans = vec![
        Span::styled(
            format!(" #{:<5}", r.number),
            if selected { t.selected } else { row },
        ),
        Span::styled(format!("{glyph} {:<13}", r.status), style),
        Span::styled(format!("{:<17}", r.bot), row),
        Span::styled(format!("{place:<15}"), row),
        Span::styled(format!("{}/{}", r.tokens_in, r.tokens_out), t.muted),
    ];
    if let Some(e) = &r.error {
        spans.push(Span::styled(format!("  {e}"), t.bad));
    }
    Line::from(spans)
}
