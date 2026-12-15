//! What every screen has (spec §17.1): the header with the navigation and
//! what waits on you, the footer with the keys valid right now and the
//! daemon's state, and the thin rules between the parts of a screen.

use super::Theme;
use crate::tui::app::{App, Connection, Screen};
use crate::tui::keys::{Hint, SAID_BY_COMPOSER, hints};
use ratatui::Frame;
use ratatui::layout::{Position, Rect};
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthStr;

/// Blank columns at the left and right edge of the header and footer.
const MARGIN: usize = 2;

/// The header, and the rule under it with the current screen underlined.
pub(super) fn header(frame: &mut Frame<'_>, app: &App, t: &Theme, line: Rect, rule: Rect) {
    let screens = ["chat", "board", "files", "git", "runs"];
    let current = match app.screen {
        Screen::Chat => 0,
        Screen::Board => 1,
        Screen::Runs => 4,
    };
    let mut spans = vec![
        Span::raw(" ".repeat(MARGIN)),
        Span::styled("forge", t.strong),
        Span::raw("   "),
    ];
    let before = MARGIN + "forge".len() + 3;
    let (tabs, underline) = tabs(&screens, current, t);
    spans.extend(tabs);
    let width = usize::from(line.width);
    let left: usize = spans.iter().map(Span::width).sum();
    // What waits on you always shows; the factory only if there's room.
    let mut right = waiting(app, t);
    let place = place(app);
    let used = |right: &[Span<'_>]| left + right.iter().map(Span::width).sum::<usize>() + MARGIN;
    if !place.is_empty() && used(&right) + 3 + place.width() + 3 <= width {
        right.push(Span::styled(format!("   {place}"), t.muted));
    }
    let gap = width.saturating_sub(used(&right)).max(2);
    spans.push(Span::raw(" ".repeat(gap)));
    spans.extend(right);
    frame.render_widget(Line::from(spans), line);

    hrule(frame, t, rule);
    let from = u16::try_from(before + underline.0).unwrap_or(u16::MAX);
    let under = Rect::new(rule.x.saturating_add(from), rule.y, underline.1, 1).intersection(rule);
    frame.render_widget(
        Span::styled("━".repeat(usize::from(under.width)), t.accent),
        under,
    );
}

/// Tabs side by side: the current one in the text color, the others muted.
/// Also where the current one starts and how wide it is, for its underline.
pub(super) fn tabs(
    names: &[&str],
    current: usize,
    t: &Theme,
) -> (Vec<Span<'static>>, (usize, u16)) {
    let mut spans = Vec::new();
    let mut underline = (0, 0);
    let mut at = 0;
    for (i, name) in names.iter().enumerate() {
        if i > 0 {
            spans.push(Span::raw("  "));
            at += 2;
        }
        if i == current {
            underline = (at, u16::try_from(name.width()).unwrap_or(0));
            spans.push(Span::styled((*name).to_string(), t.strong));
        } else {
            spans.push(Span::styled((*name).to_string(), t.muted));
        }
        at += name.width();
    }
    (spans, underline)
}

fn waiting(app: &App, t: &Theme) -> Vec<Span<'static>> {
    match app.waiting() {
        0 => vec![Span::styled("◆ 0 waiting", t.muted)],
        n => vec![
            Span::styled(format!("◆ {n}"), t.accent),
            Span::styled(" waiting", t.text),
        ],
    }
}

/// The factory, and the project runs work on if there is one.
fn place(app: &App) -> String {
    match (&app.connection, &app.project) {
        (Connection::Connected { factory, .. }, Some(project)) => format!("{factory} / {project}"),
        (Connection::Connected { factory, .. }, None) => factory.clone(),
        _ => String::new(),
    }
}

/// The rule above the footer, and the footer: keys on the left, losing
/// their last items first, and the daemon's state on the right, always.
pub(super) fn footer(frame: &mut Frame<'_>, app: &App, t: &Theme, rule: Rect, line: Rect) {
    hrule(frame, t, rule);
    let mut state = match &app.connection {
        Connection::Connected { .. } => vec![Span::styled("● forged", t.good)],
        Connection::Connecting => vec![Span::styled("○ connecting", t.muted)],
        Connection::Lost => vec![Span::styled("× forged down · retrying", t.bad)],
        Connection::NoFactory => vec![Span::styled("○ no factory yet", t.muted)],
        Connection::Refused(_) => vec![Span::styled("× no factory open", t.bad)],
    };
    if matches!(app.connection, Connection::Connected { .. }) {
        state.push(Span::styled(
            format!(" · {} running", app.running()),
            t.muted,
        ));
    }
    let state_width: usize = state.iter().map(Span::width).sum();
    let width = usize::from(line.width);
    let room = width.saturating_sub(state_width + 2 * MARGIN + 2);
    let mut spans = vec![Span::raw(" ".repeat(MARGIN))];
    spans.extend(fit_hints(&hints(app), room, t));
    let used: usize = spans.iter().map(Span::width).sum();
    let gap = width.saturating_sub(used + state_width + MARGIN).max(1);
    spans.push(Span::raw(" ".repeat(gap)));
    spans.extend(state);
    frame.render_widget(Line::from(spans), line);
}

/// The hints that fit in `room` columns, from the left: each key in the
/// text color, what it does muted. If they don't all fit, the ones the
/// composer names go first, then the last ones.
fn fit_hints(hints: &[Hint], room: usize, t: &Theme) -> Vec<Span<'static>> {
    let width = |hints: &[&Hint]| -> usize {
        let text: usize = hints.iter().map(|(k, l)| k.width() + 1 + l.width()).sum();
        text + 3 * hints.len().saturating_sub(1)
    };
    let mut kept: Vec<&Hint> = hints.iter().collect();
    while width(&kept) > room {
        let Some(spare) = kept
            .iter()
            .rposition(|(key, _)| SAID_BY_COMPOSER.contains(&key.as_ref()))
        else {
            break;
        };
        kept.remove(spare);
    }
    let mut spans = Vec::new();
    let mut used = 0;
    for (key, label) in kept {
        let gap = if spans.is_empty() { 0 } else { 3 };
        let needed = gap + key.width() + 1 + label.width();
        if used + needed > room {
            break;
        }
        used += needed;
        spans.push(Span::raw(" ".repeat(gap)));
        spans.push(Span::styled(key.to_string(), t.strong));
        spans.push(Span::styled(format!(" {label}"), t.muted));
    }
    spans
}

/// A thin rule across `area`'s first line.
pub(super) fn hrule(frame: &mut Frame<'_>, t: &Theme, area: Rect) {
    let line = Rect {
        height: area.height.min(1),
        ..area
    };
    frame.render_widget(
        Span::styled("─".repeat(usize::from(line.width)), t.rule),
        line,
    );
}

/// A thin rule down `area`'s first column, joined to the rules it meets
/// above and below.
pub(super) fn vrule(frame: &mut Frame<'_>, t: &Theme, area: Rect) {
    let buffer = frame.buffer_mut();
    for y in area.y..area.bottom() {
        if let Some(cell) = buffer.cell_mut(Position::new(area.x, y)) {
            cell.set_symbol("│").set_style(t.rule);
        }
    }
    let ends = [(area.y.checked_sub(1), "┬"), (Some(area.bottom()), "┴")];
    for (y, joint) in ends {
        let cell = y.and_then(|y| buffer.cell_mut(Position::new(area.x, y)));
        if let Some(cell) = cell.filter(|c| c.symbol() == "─") {
            cell.set_symbol(joint);
        }
    }
}

/// A rule from a vertical rule at `area`'s first column to its right edge.
pub(super) fn branch(frame: &mut Frame<'_>, t: &Theme, area: Rect) {
    hrule(frame, t, area);
    if let Some(cell) = frame.buffer_mut().cell_mut(Position::new(area.x, area.y)) {
        cell.set_symbol("├");
    }
}
