//! The lines of what goes on in the factory (spec §10.4): what went wrong
//! and why, what each bot is at and for how long, what starts next, and what
//! came of the work that's done. Which lines there are is the page's own
//! `overview`'s to say.

use super::{Line, Lines, limits, setup, usage, work};
use crate::tui::factory::{Group, Grouped, Item, is_spent};
use crate::tui::markup::gist;
use crate::tui::view::text::{cell, lasted, tail_cut};
use forge::columns::wide;
use forge::routines::{near, starts};
use forge::text::{clean, flowing};
use forge_proto::{RunStatus, RunSummary, WaitReason};
use ratatui::style::Style;
use ratatui::text::Span;

/// What stands between the parts of a line.
const SEP: &str = " · ";

pub(super) fn groups(lines: &mut Lines<'_>) {
    let now = jiff::Timestamp::now().as_millisecond();
    for grouped in lines.app.overview(now) {
        let Grouped { group, items, more } = grouped;
        lines.heading(group.name());
        // The times of a group's lines take one column.
        let whens = items.iter().filter_map(|item| when(lines, item, now));
        let whens = whens.map(|at| wide(&at) + 2).max().unwrap_or_default();
        for item in &items {
            let at = when(lines, item, now).unwrap_or_default();
            let at = Span::styled(cell(&at, whens), lines.t.muted);
            let line = match group {
                Group::Look => to_look_at(lines, item.clone(), at, now),
                Group::Now => going_on(lines, item.clone(), now),
                Group::Next => due(lines, item, at),
                Group::Lately => done(lines, item.clone(), at, &items),
                Group::Setup => Some(part(lines, item.clone(), now)),
            };
            if let Some(line) = line {
                lines.line(line);
            }
        }
        if more > 0 {
            let page = if group == Group::Next {
                "routines"
            } else {
                "runs"
            };
            lines.say(&format!("{more} more, in {page}"));
        }
    }
}

/// When a line's run ended, or its routine is due.
fn when(lines: &Lines<'_>, item: &Item, now: i64) -> Option<String> {
    let at = match item {
        Item::Run(run) => lines.app.run_numbered(*run)?.updated_at_ms,
        Item::Routine(name) => lines.app.routines.named(name)?.next_ms?,
        _ => return None,
    };
    Some(near(at, now))
}

/// What went wrong with it, in its line's words.
fn to_look_at(lines: &Lines<'_>, item: Item, at: Span<'static>, now: i64) -> Option<Line> {
    let (t, room) = (lines.t, lines.room());
    match &item {
        Item::Run(run) => {
            let run = lines.app.run_numbered(*run)?;
            let room = room.saturating_sub(at.width());
            let why = Span::styled(tail_cut(&failed(run), room), t.bad);
            Some(Line::new(item, vec![at, why]).marked("×", t.bad))
        }
        Item::Routine(name) => Some(setup::routine_line(
            lines,
            lines.app.routines.named(name)?,
            vec![Span::styled(
                tail_cut("switched itself off after failing", room),
                t.bad,
            )],
        )),
        Item::Connection(id) => {
            let server = lines.app.connection(id)?;
            Some(setup::connection_line(lines, server))
        }
        Item::Usage => Some(part(lines, item, now)),
        _ => None,
    }
}

/// `failed · cargo test exited 101`.
fn failed(run: &RunSummary) -> String {
    let why = run.error.as_deref().map(flowing);
    let why = why.filter(|why| !why.is_empty());
    why.map_or_else(|| "failed".into(), |why| format!("failed · {why}"))
}

/// What a run is for, and how it stands: how long ago it was asked, or what
/// holds it up.
fn going_on(lines: &Lines<'_>, item: Item, now: i64) -> Option<Line> {
    let Item::Run(run) = &item else {
        return None;
    };
    let (app, t) = (lines.app, lines.t);
    let run = app.run_numbered(*run)?;
    let status = forge::cards::shown(run.status, run.wait_reason);
    let look = forge::glyphs::run(status);
    let (stands, style) = match status {
        RunStatus::Running => (lasted(now - run.created_at_ms), t.muted),
        RunStatus::Waiting => (waits(run.wait_reason).into(), t.accent),
        other => (other.to_string(), t.tone(look.tone)),
    };
    // What it read from outside holds it back while it works: said whole,
    // then how it stands, and what it's for in the columns those leave.
    let tainted = run.tainted.then(|| ("! tainted".into(), t.accent));
    let parts = [
        Some((work(app, run), t.text)),
        Some((stands, style)),
        tainted,
    ];
    let all = parts.iter().flatten().count();
    let mut room = lines.room();
    let mut said = Vec::new();
    for (words, style) in parts.into_iter().flatten().rev() {
        // One column has only the `…` of words that are cut.
        if room < 2 {
            break;
        }
        let words = tail_cut(&words, room);
        room = room.saturating_sub(wide(&words) + wide(SEP));
        said.extend([Span::styled(words, style), Span::styled(SEP, t.muted)]);
    }
    // Whether there was room for what it's for, which names its card.
    let names_work = said.len() == 2 * all;
    said.pop();
    said.reverse();
    let line = Line {
        tells_of: run.status.is_active().then(|| run.bot.clone()),
        card: run.card.filter(|_| names_work),
        ..Line::new(item, said)
    };
    Some(line.marked(look.glyph, t.tone(look.tone)))
}

/// What a run waits for, in a few words.
fn waits(why: Option<WaitReason>) -> &'static str {
    match why {
        Some(WaitReason::Provider) => "waits for Claude",
        Some(WaitReason::Start) => "Claude Code doesn't start",
        Some(
            WaitReason::Permission | WaitReason::Gate | WaitReason::Budget | WaitReason::Question,
        )
        | None => "asks you",
    }
}

/// A routine that's due, and which bot it starts. One that isn't is there
/// for what came of your key, or else says how it's switched.
fn due(lines: &Lines<'_>, item: &Item, at: Span<'static>) -> Option<Line> {
    let Item::Routine(name) = item else {
        return None;
    };
    let tab = &lines.app.routines;
    let a = tab.named(name)?;
    if a.next_ms.is_none() {
        let answered = tab.said_of(name).is_some();
        let stands = Span::styled(tab.switch_word(a), lines.t.muted);
        let said = if answered { Vec::new() } else { vec![stands] };
        return Some(setup::routine_line(lines, a, said));
    }
    let room = lines.room().saturating_sub(at.width());
    let who = Span::styled(tail_cut(&starts(a), room), lines.t.muted);
    Some(setup::routine_line(lines, a, vec![at, who]))
}

/// Whether the line of another run among `items` would read the same: the
/// same bot's, with the same words.
fn has_twin(lines: &Lines<'_>, run: &RunSummary, items: &[Item]) -> bool {
    let words = outcome(lines, run).0;
    items.iter().any(|item| match item {
        Item::Run(other) if *other != run.number => {
            let other = lines.app.run_numbered(*other);
            other.is_some_and(|o| o.bot == run.bot && outcome(lines, o).0 == words)
        }
        _ => false,
    })
}

/// What came of a run, in the first words its bot said of it, after its
/// number if another line of `items` would read the same.
fn done(lines: &Lines<'_>, item: Item, at: Span<'static>, items: &[Item]) -> Option<Line> {
    let Item::Run(run) = &item else {
        return None;
    };
    let (app, t) = (lines.app, lines.t);
    let run = app.run_numbered(*run)?;
    let look = forge::glyphs::run(run.status);
    let (words, style) = outcome(lines, run);
    let twin = has_twin(lines, run, items);
    let number = twin.then(|| format!("run #{}{SEP}", run.number));
    let number = Span::styled(number.unwrap_or_default(), t.muted);
    let room = lines.room().saturating_sub(at.width() + number.width());
    let words = Span::styled(tail_cut(&words, room), style);
    Some(Line::new(item, vec![at, number, words]).marked(look.glyph, t.tone(look.tone)))
}

/// What came of a run that ended, in words.
fn outcome(lines: &Lines<'_>, run: &RunSummary) -> (String, Style) {
    let (app, t) = (lines.app, lines.t);
    match run.status {
        RunStatus::Completed => match came_of(run) {
            Some(words) => (words, t.text),
            None => (work(app, run), t.muted),
        },
        RunStatus::Failed => (failed(run), t.text),
        other => (format!("{other} · {}", work(app, run)), t.muted),
    }
}

/// The first sentence of the last thing a run's bot wrote.
pub(super) fn came_of(run: &RunSummary) -> Option<String> {
    let said = clean(run.said.as_deref()?);
    gist(&said).map(|gist| flowing(&gist.words))
}

/// A line that opens a list, or what the day used and whether a limit of
/// yours is all but.
fn part(lines: &Lines<'_>, item: Item, now: i64) -> Line {
    let t = lines.t;
    if item != Item::Usage {
        return Line::new(item, Vec::new());
    }
    let (words, style) = match &lines.app.factory.usage {
        None => ("loading…".into(), t.muted),
        Some(Err(_)) => ("× can't be read".into(), t.bad),
        Some(Ok(used)) => (usage::total(used), t.text),
    };
    let spent = lines
        .app
        .factory
        .used()
        .is_some_and(|used| is_spent(used, now));
    // A limit that's all but used is said whole, in the columns the tokens
    // leave or give up.
    let warns = limits::warning(lines.app, now);
    let after = warns.map_or(0, |warns| wide(SEP) + wide(warns));
    let words = tail_cut(&words, lines.room().saturating_sub(after));
    let mut said = vec![Span::styled(words, style)];
    if let Some(warns) = warns {
        said.extend([Span::styled(SEP, t.muted), Span::styled(warns, t.accent)]);
    }
    let line = Line::new(item, said);
    if spent {
        line.marked("!", t.accent)
    } else {
        line
    }
}

#[cfg(test)]
mod tests;
