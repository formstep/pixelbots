//! What every screen has around it (spec §17.1): the footer with the keys
//! valid right now and the daemon's state, and the thin rules and edges
//! between the parts of a screen. The header is `header`'s.

use super::Theme;
use super::text::tail_cut;
use crate::tui::app::{App, Build, Connection};
use crate::tui::keys::{Goes, Hint, hints};
use crate::tui::looking::Search;
use crate::tui::yours::Sought;
use forge::columns::wide;
use forge::text::{LEADS_CHAT, clean, place as chat_name};
use forge::when::clock;
use ratatui::Frame;
use ratatui::layout::{Position, Rect};
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};

mod at_limit;

/// Blank columns at the left and right edge of the footer.
const MARGIN: usize = super::MARGIN as usize;
/// Blank columns kept between the footer's keys and its state.
const BETWEEN: usize = 2;

/// The columns of `area` from `from` on, `width` of them.
pub(super) fn part(area: Rect, from: usize, width: usize) -> Rect {
    let columns = |n: usize| u16::try_from(n).unwrap_or(u16::MAX);
    let x = area.x.saturating_add(columns(from));
    Rect::new(x, area.y, columns(width), area.height).intersection(area)
}

/// The footer, drawn after the page: keys on the left and, on the
/// right, always, how Forge's background service is doing: in full where
/// every key fits beside it, shorter while the keys said nowhere else do,
/// and in a word before those go. How to send and how to move stay on a
/// narrow terminal. At your Claude limit
/// it says that instead, each of its forms where every key fits.
pub(super) fn footer(frame: &mut Frame<'_>, app: &App, t: &Theme, line: Rect) {
    let hints = match app.copied() {
        Some(1) => vec![Hint::new("copied", "1 line")],
        Some(rows) => vec![Hint::new("copied", format!("{rows} lines"))],
        None => hints(app),
    };
    let looking = app.looking().filter(|_| app.copied().is_none());
    let note = looking.map(looks);
    let width = usize::from(line.width);
    let needs = |hints: &[&Hint]| note.as_deref().map_or_else(|| hints_width(hints), wide);
    let room_beside = |state: &[Span<'_>]| {
        let state: usize = state.iter().map(Span::width).sum();
        width.saturating_sub(state + 2 * MARGIN + BETWEEN)
    };
    // Some keys go before the state shrinks to a word; the rest can't.
    let without = |gone: &[Goes]| {
        let stays = |hint: &&Hint| !gone.contains(&hint.goes);
        needs(&hints.iter().filter(stays).collect::<Vec<_>>())
    };
    let all = without(&[]);
    // That Forge is off is why nothing happens, so more keys go before it's
    // said in a word.
    let last = match app.connection {
        Connection::Lost => without(&[Goes::First, Goes::Next]),
        _ => without(&[Goes::First]),
    };
    let mut states: Vec<_> = match at_limit::forms(app, t) {
        Some(forms) => forms.into_iter().map(|form| (form, all)).collect(),
        None => [(Words::Full, all), (Words::Short, last), (Words::Least, 0)]
            .map(|(words, keys)| (vec![service(app, t, words)], keys))
            .into(),
    };
    let fits = |(state, keys): &(Vec<Span<'_>>, usize)| room_beside(state) >= *keys;
    let shown = states.iter().position(fits).unwrap_or(states.len() - 1);
    let (state, _) = states.swap_remove(shown);
    let state_width: usize = state.iter().map(Span::width).sum();
    let mut spans = vec![Span::raw(" ".repeat(MARGIN))];
    let room = room_beside(&state);
    match note {
        Some(note) => spans.push(Span::styled(tail_cut(&note, room), t.text)),
        None => spans.extend(fit_hints(&hints, room, t)),
    }
    let used: usize = spans.iter().map(Span::width).sum();
    let gap = width.saturating_sub(used + state_width + MARGIN).max(1);
    spans.push(Span::raw(" ".repeat(gap)));
    spans.extend(state);
    frame.render_widget(Line::from(spans), line);
}

/// What's said, in the keys' place, of looking for a message.
fn looks(search: &Search) -> String {
    match search {
        Search::Mention(sought) => {
            let bot = clean(&sought.bot);
            let message = format!("{bot}'s message of {}", clock(sought.at_ms));
            if sought.missing {
                let chat = chat_name(&sought.channel, LEADS_CHAT);
                format!("{message} isn't in {chat}")
            } else {
                format!("looking for {message}…")
            }
        }
        Search::Yours(Sought::Looking { .. }) => "looking for your previous message…".into(),
        Search::Yours(Sought::NoneHere) => "no earlier message of yours here".into(),
        Search::Yours(Sought::NoneIn(count)) => {
            format!("none of yours in the last {count} · ^p looks on")
        }
        Search::Yours(Sought::NoneBefore(count)) => {
            format!("none of yours in {count} older ones · ^p looks on")
        }
        Search::Yours(Sought::Failed(why)) => {
            format!(
                "^p tries again · older messages didn't load: {}",
                clean(why)
            )
        }
    }
}

/// How much the footer's state says.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Words {
    /// `× Forge stopped · waiting for it…`
    Full,
    /// `× Forge is off · waiting for it…`
    Short,
    /// `● on`: a glyph and a word, where the keys need the room.
    Least,
}

/// Forge's background service (`forged`) in plain words: that it's on, or
/// what's wrong in its place.
fn service(app: &App, t: &Theme, words: Words) -> Span<'static> {
    let by = |full, short, least, style| {
        let says = match words {
            Words::Full => full,
            Words::Short => short,
            Words::Least => least,
        };
        Span::styled(says, style)
    };
    match &app.connection {
        Connection::Connected { build, .. } => match build {
            Build::This => by("● Forge is on", "● Forge is on", "● on", t.good),
            Build::Another => {
                let another = "! another build of Forge runs";
                by(another, another, "! another build", t.bad)
            }
        },
        Connection::Connecting => by(
            "○ starting Forge…",
            "○ starting Forge…",
            "○ starting…",
            t.muted,
        ),
        Connection::Lost => by(
            "× Forge stopped · waiting for it…",
            "× Forge is off · waiting for it…",
            "× off",
            t.bad,
        ),
        Connection::AnotherVersion => by(
            "! another version of Forge runs · open it again",
            "! another version of Forge runs",
            "! open it again",
            t.bad,
        ),
        Connection::NoFactory => Span::styled("○ no factory yet", t.muted),
        Connection::Refused(_) => Span::styled("× no factory open", t.bad),
    }
}

/// How wide `hints` are side by side.
fn hints_width(hints: &[&Hint]) -> usize {
    let text = hints.iter().map(|h| wide(&h.key) + 1 + wide(&h.does));
    text.sum::<usize>() + 3 * hints.len().saturating_sub(1)
}

/// The hints that fit in `room` columns, from the left: each key in the
/// text color, what it does muted. If they don't all fit, the ones said
/// elsewhere go first, as each [says](Hint::goes); then those that have
/// [shorter words](Hint::or) say those; then an ask's answers go, which its
/// card has, all at once, then the last ones.
fn fit_hints(hints: &[Hint], room: usize, t: &Theme) -> Vec<Span<'static>> {
    let mut hints = hints.to_vec();
    let needs = |hints: &[Hint]| hints_width(&hints.iter().collect::<Vec<_>>());
    if needs(&hints) > room {
        while needs(&hints) > room
            && let Some(spare) = hints.iter().rposition(|hint| hint.goes == Goes::First)
        {
            hints.remove(spare);
        }
        if needs(&hints) > room {
            for hint in &mut hints {
                hint.does = hint.short.map_or(hint.does.clone(), Into::into);
            }
        }
    }
    let mut kept: Vec<&Hint> = hints.iter().collect();
    for when in [Goes::Next, Goes::OnTheCard, Goes::Last, Goes::NextToLast] {
        while hints_width(&kept) > room
            && let Some(spare) = kept.iter().rposition(|hint| hint.goes == when)
        {
            if when == Goes::OnTheCard {
                kept.retain(|hint| hint.goes != when);
            } else {
                kept.remove(spare);
            }
        }
    }
    let mut spans = Vec::new();
    let mut used = 0;
    for Hint { key, does, .. } in kept {
        let gap = if spans.is_empty() { 0 } else { 3 };
        let needed = gap + wide(key) + 1 + wide(does);
        if used + needed > room {
            break;
        }
        used += needed;
        spans.push(Span::raw(" ".repeat(gap)));
        spans.push(Span::styled(key.to_string(), t.strong));
        spans.push(Span::styled(format!(" {does}"), t.muted));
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

/// The edge between two panes side by side, in `area`'s first column: only
/// space, with the row picked lit up to it. Without color it's a line,
/// joined to the rules it meets: above, below, and at its right.
pub(super) fn edge(frame: &mut Frame<'_>, area: Rect) {
    let buffer = frame.buffer_mut();
    let mut line = false;
    for y in area.y..area.bottom() {
        let beside = area.x.checked_sub(1).map(|x| Position::new(x, y));
        let beside = beside.and_then(|at| buffer.cell(at)).map(|cell| cell.bg);
        let background = beside.unwrap_or(Color::Reset);
        line |= background == Color::Reset;
        let after = buffer.cell(Position::new(area.x.saturating_add(1), y));
        let meets = after.is_some_and(|cell| "─━".contains(cell.symbol()));
        if let Some(cell) = buffer.cell_mut(Position::new(area.x, y)) {
            let style = Style::new().fg(background).bg(background);
            let symbol = if meets { "├" } else { "│" };
            cell.set_symbol(symbol).set_style(style);
        }
    }
    let ends = [(area.y.checked_sub(1), "┬"), (Some(area.bottom()), "┴")];
    for (y, joint) in ends.into_iter().filter(|_| line) {
        let cell = y.and_then(|y| buffer.cell_mut(Position::new(area.x, y)));
        if let Some(cell) = cell.filter(|c| c.symbol() == "─") {
            cell.set_symbol(joint);
        }
    }
}

#[cfg(test)]
mod tests;
