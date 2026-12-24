//! The lines of what goes on in the factory (spec §10.4): what went wrong
//! and why, what each bot is at and for how long, what starts next, and what
//! came of the work that's done. Which lines there are is the page's own
//! `overview`'s to say.

use super::{Line, Lines, setup, usage, work};
use crate::tui::factory::{Group, Grouped, Item, is_spent};
use crate::tui::markup::gist;
use crate::tui::view::text::{cell, lasted, tail_cut};
use forge::columns::wide;
use forge::routines::{near, starts};
use forge::text::{clean, flowing};
use forge_proto::{RunStatus, RunSummary, WaitReason};
use ratatui::style::Style;
use ratatui::text::Span;

pub(super) fn groups(lines: &mut Lines<'_>) {
    let now = jiff::Timestamp::now().as_millisecond();
    for grouped in lines.app.overview(now) {
        let Grouped { group, items, more } = grouped;
        lines.heading(group.name());
        // The times of a group's lines take one column.
        let whens = items.iter().filter_map(|item| when(lines, item, now));
        let whens = whens.map(|at| wide(&at) + 2).max().unwrap_or_default();
        for item in items {
            let at = when(lines, &item, now).unwrap_or_default();
            let at = Span::styled(cell(&at, whens), lines.t.muted);
            let line = match group {
                Group::Look => to_look_at(lines, item, at),
                Group::Now => going_on(lines, item, now),
                Group::Next => due(lines, &item, at),
                Group::Lately => done(lines, item, at),
                Group::Setup => Some(part(lines, item)),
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
fn to_look_at(lines: &Lines<'_>, item: Item, at: Span<'static>) -> Option<Line> {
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
        Item::Usage => Some(part(lines, item)),
        _ => None,
    }
}

/// `failed · cargo test exited 101`.
fn failed(run: &RunSummary) -> String {
    let why = run.error.as_deref().map(flowing);
    let why = why.filter(|why| !why.is_empty());
    why.map_or_else(|| "failed".into(), |why| format!("failed · {why}"))
}

/// What a run is for, and how it stands: for how long it's been at work, or
/// what holds it up.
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
    let mut after = vec![(stands, style)];
    // What it read from outside holds it back while it works.
    after.extend(run.tainted.then(|| ("! tainted".into(), t.accent)));
    let taken: usize = after.iter().map(|(words, _)| wide(words) + 3).sum();
    let what = tail_cut(&work(app, run), lines.room().saturating_sub(taken));
    let mut said = vec![Span::styled(what, t.text)];
    for (words, style) in after {
        said.push(Span::styled(" · ", t.muted));
        said.push(Span::styled(words, style));
    }
    let line = Line {
        card: run.card,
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

fn due(lines: &Lines<'_>, item: &Item, at: Span<'static>) -> Option<Line> {
    let Item::Routine(name) = item else {
        return None;
    };
    let a = lines.app.routines.named(name)?;
    let room = lines.room().saturating_sub(at.width());
    let who = Span::styled(tail_cut(&starts(a), room), lines.t.muted);
    Some(setup::routine_line(lines, a, vec![at, who]))
}

/// What came of a run, in the first words its bot said of it.
fn done(lines: &Lines<'_>, item: Item, at: Span<'static>) -> Option<Line> {
    let Item::Run(run) = &item else {
        return None;
    };
    let (app, t) = (lines.app, lines.t);
    let run = app.run_numbered(*run)?;
    let look = forge::glyphs::run(run.status);
    let came = came_of(run);
    let (words, style): (String, Style) = match run.status {
        RunStatus::Completed => match came {
            Some(words) => (words, t.text),
            None => (work(app, run), t.muted),
        },
        RunStatus::Failed => (failed(run), t.text),
        other => (format!("{other} · {}", work(app, run)), t.muted),
    };
    let room = lines.room().saturating_sub(at.width());
    let words = Span::styled(tail_cut(&words, room), style);
    Some(Line::new(item, vec![at, words]).marked(look.glyph, t.tone(look.tone)))
}

/// The first sentence of the last thing a run's bot wrote.
pub(super) fn came_of(run: &RunSummary) -> Option<String> {
    let said = clean(run.said.as_deref()?);
    gist(&said).map(|gist| flowing(&gist.words))
}

/// A line that opens a list, or what the day used.
fn part(lines: &Lines<'_>, item: Item) -> Line {
    let t = lines.t;
    if item != Item::Usage {
        return Line::new(item, Vec::new());
    }
    let (words, style) = match &lines.app.factory.usage {
        None => ("loading…".into(), t.muted),
        Some(Err(_)) => ("× can't be read".into(), t.bad),
        Some(Ok(used)) => (usage::total(used), t.text),
    };
    let spent = lines.app.factory.used().is_some_and(is_spent);
    let line = Line::new(item, vec![Span::styled(words, style)]);
    if spent {
        line.marked("!", t.accent)
    } else {
        line
    }
}

#[cfg(test)]
mod tests;
