//! What every screen has (spec §17.1): the header with the navigation and
//! what waits on you, the footer with the keys valid right now and the
//! daemon's state, and the thin rules between the parts of a screen.

use super::Theme;
use crate::tui::app::{App, Connection, Focus, Screen};
use crate::tui::keys::{Hint, SAID_BY_COMPOSER, hints};
use forge::columns::wide;
use ratatui::Frame;
use ratatui::layout::{Position, Rect};
use ratatui::text::{Line, Span};

/// Blank columns at the left and right edge of the header and footer.
const MARGIN: usize = 2;

/// The header, and the rule under it with the current screen underlined.
/// While you navigate, the current screen stands between `‹` and `›`:
/// that's what ←/→ move.
pub(super) fn header(frame: &mut Frame<'_>, app: &App, t: &Theme, line: Rect, rule: Rect) {
    let names = Screen::ALL.map(Screen::name);
    let mut spans = vec![
        Span::raw(" ".repeat(MARGIN)),
        Span::styled("forge", t.strong),
        Span::raw("   "),
    ];
    let before = MARGIN + "forge".len() + 3;
    let width = usize::from(line.width);
    // What waits on you always shows: in a narrow terminal the tabs stand
    // a column closer to leave it room.
    let mut right = waiting(app, t);
    let words: usize = names.iter().map(|n| wide(n)).sum();
    let waits: usize = right.iter().map(Span::width).sum();
    let roomy = |apart: usize| before + words + apart * (names.len() - 1) + 2 + waits + MARGIN;
    let apart = if roomy(TAB_GAP) <= width { TAB_GAP } else { 1 };
    let (mut tabs, underline) = spaced(&names, app.screen.index(), t, apart);
    if app.focus == Focus::Navigating {
        // The spaces around the current tab are its marks' places.
        spans.pop();
        spans.push(Span::raw("  "));
        tabs = marked(tabs, app.screen.index(), t, apart);
    }
    spans.extend(tabs);
    let left: usize = spans.iter().map(Span::width).sum();
    // The factory shows only if there's room.
    let place = place(app);
    let used = |right: &[Span<'_>]| left + right.iter().map(Span::width).sum::<usize>() + MARGIN;
    if !place.is_empty() && used(&right) + 3 + wide(&place) + 3 <= width {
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

/// `tabs`, set `gap` columns apart, with `‹` and `›` around the current
/// one, in the last column of the gap before it and the first of the gap
/// after, so nothing moves. The caller leaves one column less before the
/// first tab.
fn marked(tabs: Vec<Span<'static>>, current: usize, t: &Theme, gap: usize) -> Vec<Span<'static>> {
    let mut out = Vec::with_capacity(tabs.len() + 2);
    // `tabs` is name, gap, name, gap, …: the current name is at 2 × current.
    let at = current * 2;
    for (i, span) in tabs.into_iter().enumerate() {
        if i == at {
            out.push(Span::styled("‹", t.accent));
            out.push(span.style(t.picked.patch(t.strong)));
            out.push(Span::styled("›", t.accent));
        } else if i + 1 == at || i == at + 1 {
            out.push(Span::raw(" ".repeat(gap.saturating_sub(1))));
        } else {
            out.push(span);
        }
    }
    if at > 0 {
        // The first tab's left mark took the caller's spare column instead.
        out.insert(0, Span::raw(" "));
    }
    out
}

/// A screen that isn't built yet says so, and how to leave (spec §17.4).
pub(super) fn soon(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    let what = match app.screen {
        Screen::Git => "Git (branches, pull requests, commits, diffs) isn't in this version yet.",
        Screen::Chat
        | Screen::Board
        | Screen::Files
        | Screen::Runs
        | Screen::Settings
        | Screen::Waiting
        | Screen::Memory
        | Screen::Secrets => return,
    };
    let lines = [
        Line::from(Span::styled(what, t.text)),
        Line::from(Span::styled(
            "←/→ go to another screen · / lists what you can do today",
            t.muted,
        )),
    ];
    for (line, y) in lines
        .into_iter()
        .zip(area.y.saturating_add(1)..area.bottom())
    {
        let row = Rect::new(area.x + 2, y, area.width.saturating_sub(4), 1);
        frame.render_widget(line, row);
    }
}

/// The columns between two tabs, where there's room.
const TAB_GAP: usize = 2;

/// Tabs side by side: the current one in the text color, the others muted.
/// Also where the current one starts and how wide it is, for its underline.
pub(super) fn tabs(
    names: &[&str],
    current: usize,
    t: &Theme,
) -> (Vec<Span<'static>>, (usize, u16)) {
    spaced(names, current, t, TAB_GAP)
}

/// [`tabs`], `gap` columns apart.
fn spaced(
    names: &[&str],
    current: usize,
    t: &Theme,
    gap: usize,
) -> (Vec<Span<'static>>, (usize, u16)) {
    let mut spans = Vec::new();
    let mut underline = (0, 0);
    let mut at = 0;
    for (i, name) in names.iter().enumerate() {
        if i > 0 {
            spans.push(Span::raw(" ".repeat(gap)));
            at += gap;
        }
        if i == current {
            underline = (at, u16::try_from(wide(name)).unwrap_or(0));
            spans.push(Span::styled((*name).to_string(), t.strong));
        } else {
            spans.push(Span::styled((*name).to_string(), t.muted));
        }
        at += wide(name);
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

/// Blank columns kept between the footer's keys and its state.
const BETWEEN: usize = 3;

/// The rule above the footer, and the footer: keys on the left and, on the
/// right, always, how Forge's background service is doing: in full where
/// every key fits beside it, shorter while the keys said nowhere else do,
/// and in a word before those go. How to send and how to move stay on a
/// narrow terminal.
pub(super) fn footer(frame: &mut Frame<'_>, app: &App, t: &Theme, rule: Rect, line: Rect) {
    hrule(frame, t, rule);
    let hints = hints(app);
    let width = usize::from(line.width);
    let all = hints_width(&hints.iter().collect::<Vec<_>>());
    let room_beside = |state: &[Span<'_>]| {
        let state: usize = state.iter().map(Span::width).sum();
        width.saturating_sub(state + 2 * MARGIN + BETWEEN)
    };
    // The keys the composer's own line names can go before the state
    // shrinks to a word; the rest can't.
    let unsaid: Vec<&Hint> = hints
        .iter()
        .filter(|(key, _)| !SAID_BY_COMPOSER.contains(&key.as_ref()))
        .collect();
    let needed = [(Words::Full, all), (Words::Short, hints_width(&unsaid))];
    let state = needed
        .into_iter()
        .map(|(words, keys)| (service(app, t, words), keys))
        .find(|(state, keys)| room_beside(state) >= *keys)
        .map_or_else(|| service(app, t, Words::Least), |(state, _)| state);
    let state_width: usize = state.iter().map(Span::width).sum();
    let mut spans = vec![Span::raw(" ".repeat(MARGIN))];
    spans.extend(fit_hints(&hints, room_beside(&state), t));
    let used: usize = spans.iter().map(Span::width).sum();
    let gap = width.saturating_sub(used + state_width + MARGIN).max(1);
    spans.push(Span::raw(" ".repeat(gap)));
    spans.extend(state);
    frame.render_widget(Line::from(spans), line);
}

/// How much the footer's state says.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Words {
    /// `● Forge's background service is running · 1 bot working · …`
    Full,
    /// `● Forge is on · 1 bot working`
    Short,
    /// `● on`: a glyph and a word, where the keys need the room.
    Least,
}

/// Forge's background service (`forged`) in plain words: whether it's
/// running, how many bots are at work, and what waits on you.
fn service(app: &App, t: &Theme, words: Words) -> Vec<Span<'static>> {
    let one = |text: &str, style| vec![Span::styled(text.to_string(), style)];
    let by = |full: &str, short: &str, least: &str, style| {
        one(
            match words {
                Words::Full => full,
                Words::Short => short,
                Words::Least => least,
            },
            style,
        )
    };
    match &app.connection {
        Connection::Connected { .. } => {
            let mut spans = by(
                "● Forge's background service is running",
                "● Forge is on",
                "● on",
                t.good,
            );
            if words == Words::Least {
                return spans;
            }
            let work = match app.running() {
                0 => "no bot working".to_string(),
                1 => "1 bot working".to_string(),
                n => format!("{n} bots working"),
            };
            spans.push(Span::styled(format!(" · {work}"), t.muted));
            // The header counts them too; here only where there's room.
            if words == Words::Full && app.waiting() > 0 {
                spans.push(Span::styled(" · ", t.muted));
                spans.push(Span::styled(
                    format!("◆ {} waiting on you", app.waiting()),
                    t.accent,
                ));
            }
            spans
        }
        Connection::Connecting => by(
            "○ starting Forge's background service…",
            "○ starting Forge…",
            "○ starting…",
            t.muted,
        ),
        Connection::Lost => by(
            "× Forge's background service isn't running · starting it again…",
            "× Forge is off · starting it…",
            "× off",
            t.bad,
        ),
        Connection::NoFactory => one("○ no factory yet", t.muted),
        Connection::Refused(_) => one("× no factory open", t.bad),
    }
}

/// How wide `hints` are side by side.
fn hints_width(hints: &[&Hint]) -> usize {
    let text: usize = hints.iter().map(|(k, l)| wide(k) + 1 + wide(l)).sum();
    text + 3 * hints.len().saturating_sub(1)
}

/// The hints that fit in `room` columns, from the left: each key in the
/// text color, what it does muted. If they don't all fit, the ones the
/// composer names go first, then the last ones.
fn fit_hints(hints: &[Hint], room: usize, t: &Theme) -> Vec<Span<'static>> {
    let mut kept: Vec<&Hint> = hints.iter().collect();
    while hints_width(&kept) > room {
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
        let needed = gap + wide(key) + 1 + wide(label);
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
