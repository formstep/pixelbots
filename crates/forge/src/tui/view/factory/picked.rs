//! What's picked in one of the factory page's lists, in full: a bot and
//! what it did last, a connection, the newest runs or events, and the list a
//! line opens. A run is drawn by `run`, a routine by `routines`, what the day
//! used by `usage` and your limits by `limits`.

use super::{counted, limits, run, setup, usage, work};
use crate::tui::app::{App, Part};
use crate::tui::factory::Item;
use crate::tui::log::describe;
use crate::tui::spots::Target;
use crate::tui::view::panes::Shown;
use crate::tui::view::reading::Whole;
use crate::tui::view::rows::Row;
use crate::tui::view::runs::time_of;
use crate::tui::view::text::{cell, clock_seconds, tail_cut, wrap};
use crate::tui::view::{Theme, avatar, routines};
use forge::routines::near;
use forge::text::{clean, flowing};
use forge_proto::{BotInfo, McpConnect, McpServerInfo, RunSummary};
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::Span;

/// The column a detail's values start in.
pub(super) const LABEL: usize = 9;
/// The columns a run's or an event's time takes.
const WHEN: usize = 16;

/// What's picked, to show in `area`, but for what its line in the list has
/// `shown`; nothing if nothing is.
pub(super) fn whole(app: &App, t: &Theme, area: Rect, shown: &Shown) -> Option<Whole> {
    let width = usize::from(area.width).max(LABEL + 10);
    let (top, recent) = match app.factory_item()? {
        Item::Run(run) => return Some(run::whole(app, app.run_numbered(run)?, t, width, shown)),
        Item::Routine(name) => {
            let a = app.routines.named(&name)?;
            return Some(routines::whole(app, a, t, width, shown));
        }
        Item::Usage => (
            used(app, t, width, usize::from(area.height), shown),
            Vec::new(),
        ),
        Item::Bot(id) => {
            let bot = app.bots.iter().find(|b| b.id == id)?;
            (
                about_bot(app, bot, t, width, shown),
                recent_runs(app, t, width, app.runs_of(&bot.id), Whose::ItsBots),
            )
        }
        Item::Connection(id) => {
            let server = app.connection(&id)?;
            (about_connection(app, server, t, width, shown), Vec::new())
        }
        Item::Page(part @ (Part::Bots | Part::Routines | Part::Connections)) => {
            let mut rows = vec![Row::text(0, part.name(), t.strong), Row::blank()];
            rows.extend(setup::preview(app, t, part, area.width));
            (rows, Vec::new())
        }
        Item::Page(Part::Runs) => (
            told(
                t,
                width,
                "runs",
                "Everything bots did, each with its steps.",
            ),
            earlier_runs(app, t, width),
        ),
        Item::Page(Part::Log) => (
            told(t, width, "log", "Every event on a line, to search."),
            newest_events(app, t, width),
        ),
        // No line opens the page it's on.
        Item::Page(Part::Overview) => return None,
    };
    Some(Whole::new(top, recent))
}

/// Whose runs a list of them has.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Whose {
    /// One bot's, which the page names already.
    ItsBots,
    Anyones,
}

/// Your limits, and what the day's work used. The day's total stands low, so
/// where `height` rows cut it, it goes under its title.
fn used(app: &App, t: &Theme, width: usize, height: usize, shown: &Shown) -> Vec<Row> {
    let mut rows = limits::rows(app, t, width, jiff::Timestamp::now().as_millisecond());
    rows.push(Row::blank());
    let title = rows.len();
    let (today, total) = usage::rows(app, t, width, shown);
    rows.extend(today);
    let is_cut = rows.len() > height && total.is_some_and(|at| title + at + 1 >= height);
    let total = app.factory.used().map(usage::total);
    if let Some(total) = total.filter(|total| is_cut && !shown.says(total)) {
        let total = Row::text(0, tail_cut(&total, width), t.text);
        rows.insert(title + 1, total);
    }
    rows
}

/// A title, and what it's of in a sentence.
fn told(t: &Theme, width: usize, title: &str, about: &str) -> Vec<Row> {
    let mut rows = vec![Row::text(0, title, t.strong)];
    rows.extend(said(about, width, t.muted));
    rows
}

pub(super) fn said(text: &str, width: usize, style: Style) -> impl Iterator<Item = Row> {
    let lines = wrap(text, width).into_iter();
    lines.map(move |l| Row::text(0, l, style))
}

/// `label` and what it's of, its lines after the first under its words.
pub(super) fn labelled(t: &Theme, width: usize, label: &str, text: &str) -> Vec<Row> {
    let lines = wrap(&clean(text), width.saturating_sub(LABEL).max(1));
    let row = |(i, line): (usize, String)| {
        let label = if i == 0 { label } else { "" };
        let label = Span::styled(cell(label, LABEL), t.muted);
        Row::new(0, vec![label, Span::styled(line, t.text)])
    };
    lines.into_iter().enumerate().map(row).collect()
}

fn about_bot(app: &App, bot: &BotInfo, t: &Theme, width: usize, shown: &Shown) -> Vec<Row> {
    let mut title = avatar::line(app, t, &bot.id);
    title.push(Span::raw(" "));
    title.push(Span::styled(clean(&bot.id), t.strong));
    let mut rows = vec![Row::new(0, title)];
    let about = clean(&bot.description);
    if !shown.says(&flowing(&about)) {
        rows.extend(said(&about, width, t.muted));
    }
    let mut facts = Vec::new();
    // What it's doing, the newest of its runs says.
    let notes = usize::try_from(bot.notes).unwrap_or(usize::MAX);
    if notes > 0 && !shown.says(&counted(notes, "note")) {
        facts.extend(labelled(t, width, "notes", &format!("{notes} waiting")));
    }
    // What its runs took, usage says of each bot; whether one of these is
    // on, the routines' own list.
    let by = setup::routines_of(app, &bot.id);
    if !by.is_empty() {
        facts.extend(labelled(t, width, "routines", &by.join(", ")));
    }
    if !facts.is_empty() {
        rows.push(Row::blank());
        rows.extend(facts);
    }
    rows
}

/// The first of `runs`, each a click from its steps: the newest of a bot, or
/// anyone's from before those the page lists, each by its bot.
fn recent_runs<'a>(
    app: &App,
    t: &Theme,
    width: usize,
    runs: impl Iterator<Item = &'a RunSummary>,
    whose: Whose,
) -> Vec<Row> {
    /// More than any terminal is tall.
    const MOST: usize = 200;
    let now = jiff::Timestamp::now().as_millisecond();
    let heading = match whose {
        Whose::ItsBots => "recent",
        Whose::Anyones => "earlier",
    };
    let mut rows = vec![Row::blank(), Row::text(0, heading, t.muted)];
    rows.extend(runs.take(MOST).map(|run| {
        let look = forge::glyphs::run(forge::cards::shown(run.status, run.wait_reason));
        let mut words = vec![format!("run #{} {}", run.number, run.status)];
        if whose == Whose::Anyones {
            words.insert(0, clean(&run.bot));
        }
        if run.card.is_some() {
            words.push(work(app, run));
        }
        if run.tainted {
            words.push("! tainted".into());
        }
        let words = words.join(" · ");
        Row::new(
            0,
            vec![
                Span::styled(cell(&near(time_of(run), now), WHEN), t.muted),
                Span::styled(format!("{} ", look.glyph), t.tone(look.tone)),
                Span::styled(tail_cut(&words, width.saturating_sub(WHEN + 2)), t.text),
            ],
        )
        .on(Target::Run(run.number))
    }));
    if rows.len() == 2 {
        rows.push(Row::text(0, "nothing yet", t.muted));
    }
    rows
}

/// The runs that the page's first list has no line for, if there are any.
fn earlier_runs(app: &App, t: &Theme, width: usize) -> Vec<Row> {
    let listed = app.factory_items();
    let earlier = app
        .runs
        .iter()
        .filter(|r| !listed.contains(&Item::Run(r.number)));
    let mut earlier = earlier.peekable();
    if earlier.peek().is_none() {
        return Vec::new();
    }
    recent_runs(app, t, width, earlier, Whose::Anyones)
}

/// The newest events, once the log has loaded.
fn newest_events(app: &App, t: &Theme, width: usize) -> Vec<Row> {
    const TIME: usize = 10;
    let leads = app.leads_chat();
    let events = app.log.events.iter().rev();
    let rows = events.map(|e| {
        let at = Span::styled(cell(&clock_seconds(e.ts_ms), TIME), t.muted);
        let what = tail_cut(&describe(e, &leads), width.saturating_sub(TIME));
        Row::new(0, vec![at, Span::styled(what, t.text)])
    });
    let mut rows: Vec<Row> = rows.collect();
    if !rows.is_empty() {
        rows.splice(0..0, [Row::blank(), Row::text(0, "recent", t.muted)]);
    }
    rows
}

fn about_connection(
    app: &App,
    server: &McpServerInfo,
    t: &Theme,
    width: usize,
    shown: &Shown,
) -> Vec<Row> {
    // Whether bots can use it, its rows say: why it failed, whether it runs
    // now, or how to connect it.
    let name = clean(&server.id);
    let mut rows = vec![Row::text(0, tail_cut(&name, width), t.strong)];
    rows.extend(said(
        "Tools from outside Forge that bots can call.",
        width,
        t.muted,
    ));
    rows.push(Row::blank());
    if let Some(why) = &server.last_error {
        rows.extend(labelled(t, width, "failed", why));
    }
    rows.extend(labelled(t, width, "reach", &server.reach));
    let tools = server
        .tools
        .map(|n| usize::try_from(n).unwrap_or(usize::MAX));
    // forged knows them once it has started the server since it started
    // itself.
    let unlisted = || "tools listed once it starts".into();
    let tools = tools.map_or_else(unlisted, |n| counted(n, "tool"));
    rows.extend(labelled(t, width, "offers", &tools));
    let each = match (server.instances.as_str(), server.running) {
        ("per-run", _) => "one of its own for each run",
        (_, true) if shown.says("running") => "shared by all runs",
        (_, true) => "shared by all runs, running now",
        (_, false) => "shared by all runs, started when one needs it",
    };
    rows.extend(labelled(t, width, "runs", each));
    if !server.connected && server.connect != McpConnect::Nothing {
        rows.push(Row::blank());
        let how = format!("Connect it with /connect {name} in the chat, or in the settings.");
        rows.extend(said(&how, width, t.accent));
    } else if app.waits_for_ok(server) {
        rows.push(Row::blank());
        let how = "No bot can use it until you allow it: it's in Waiting.";
        rows.extend(said(how, width, t.accent));
    }
    rows
}
