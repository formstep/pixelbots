//! A run that's picked on the factory page (spec §10.4): what it was asked,
//! what it asks now or why it failed, and what came of it, in its bot's own
//! words; its newest steps while it isn't done. All its steps are on the
//! runs' page, a key away.

use super::overview::came_of;
use super::picked::{LABEL, labelled, said};
use super::{asked_of, card};
use crate::tui::app::App;
use crate::tui::markup::{Reply, gist};
use crate::tui::spots::Target;
use crate::tui::view::Theme;
use crate::tui::view::panes::Shown;
use crate::tui::view::reading::Whole;
use crate::tui::view::rows::Row;
use crate::tui::view::runs::{became, number_width, step, tainted, took};
use crate::tui::view::text::{tail_cut, wrap};
use crate::tui::view::words::{HANG, Words};
use forge::text::{LEADS_CHAT, clean, flowing};
use forge_proto::{Ask, RunStatus, RunSummary};

/// Run `run`, but for what its line in the list has `shown`.
pub(super) fn whole(app: &App, run: &RunSummary, t: &Theme, width: usize, shown: &Shown) -> Whole {
    let mut title = format!("run #{}", run.number);
    if shown.is_empty() {
        title = format!("{} · {title} {}", clean(&run.bot), became(run));
    }
    let mut top = vec![Row::text(0, title, t.strong)];
    top.extend(facts(app, run, t, width, shown));
    let why = run.error.as_deref().map(clean);
    if let Some(why) = why.filter(|why| !shown.says(&flowing(why))) {
        top.extend(said(&why, width, t.bad));
    }
    if run.tainted {
        top.extend(said(&tainted(run), width, t.accent));
    }
    let words = answer(app, run, t, width, shown);
    if !words.is_empty() {
        top.push(Row::blank());
        top.extend(words);
    }
    let steps = if run.status == RunStatus::Completed {
        Vec::new()
    } else {
        newest_steps(app, run, t, width)
    };
    Whole::new(top, steps)
}

/// What it was for, how long it took and what it asks you, each unless its
/// line says it.
fn facts(app: &App, run: &RunSummary, t: &Theme, width: usize, shown: &Shown) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut say = |label: &str, text: &str| -> usize {
        let from = rows.len();
        if !shown.says(&flowing(text)) {
            rows.extend(labelled(t, width, label, text));
        }
        from
    };
    let asks = app.asks.iter().find(|a| a.run == Some(run.number));
    if let Some(ask) = asks {
        // A permission is asked for what it does: `run cargo test`.
        let label = match ask.ask {
            Ask::Permission(_) => "asks to",
            _ => "asks",
        };
        say(label, &forge::asks::what(ask, LEADS_CHAT));
    }
    if let Some(routine) = &run.routine {
        say("routine", routine);
    }
    if let Some(asked) = asked_of(run) {
        say(
            "asked",
            &begins(&flowing(&asked), width.saturating_sub(LABEL)),
        );
    }
    if let Some(took) = took(run) {
        say("took", &took);
    }
    if let Some((number, card)) = run.card.zip(card(app, run)) {
        let from = say("card", &card);
        for row in &mut rows[from..] {
            *row = std::mem::take(row).on(Target::Link(number));
        }
    }
    rows
}

/// How a long message begins, in three lines `width` columns wide: what came
/// of it is to be in view under that. The chat has the message.
fn begins(asked: &str, width: usize) -> String {
    const LINES: usize = 3;
    let mut lines = wrap(asked, width.max(1));
    if lines.len() > LINES {
        let rest = lines.split_off(LINES - 1).join(" ");
        lines.push(tail_cut(&rest, width));
    }
    lines.join(" ")
}

/// The last thing its bot wrote, but for the first sentence where its line
/// says that whole. Until it's loaded, how it begins.
fn answer(app: &App, run: &RunSummary, t: &Theme, width: usize, shown: &Shown) -> Vec<Row> {
    let detail = app.detail.as_ref().filter(|d| d.run.number == run.number);
    let whole = detail.and_then(|d| d.said.as_deref());
    let Some(text) = whole.or(run.said.as_deref()) else {
        return Vec::new();
    };
    let text = clean(text.trim_end());
    let first = came_of(run).filter(|words| shown.says(words));
    let text = match (first, gist(&text)) {
        // The line may have been told of an earlier reply.
        (Some(first), Some(gist)) if first == flowing(&gist.words) => gist.others,
        _ => text,
    };
    let text = text.trim_matches('\n');
    if text.is_empty() {
        return Vec::new();
    }
    let words = Words {
        text,
        links: app.links(text),
        you: Vec::new(),
        t,
        width: width.saturating_sub(usize::from(HANG)).max(1),
    };
    words.bots(Reply::Whole)
}

/// Its newest steps, the newest first.
fn newest_steps(app: &App, run: &RunSummary, t: &Theme, width: usize) -> Vec<Row> {
    const MOST: usize = 8;
    let detail = app.detail.as_ref().filter(|d| d.run.number == run.number);
    let heading = [Row::blank(), Row::text(0, "newest steps", t.muted)];
    let Some(detail) = detail else {
        let rows: Vec<Row> = match app.unread(run.number) {
            Some(why) => said(&format!("can't be read: {}", clean(why)), width, t.bad).collect(),
            None => vec![Row::text(0, "loading…", t.muted)],
        };
        return heading.into_iter().chain(rows).collect();
    };
    if detail.steps.is_empty() {
        return Vec::new();
    }
    let number = number_width(&detail.steps);
    let steps = detail.steps.iter().rev().take(MOST);
    let steps = steps.map(|s| step(s, t, number, width));
    heading.into_iter().chain(steps).collect()
}

#[cfg(test)]
mod tests;
