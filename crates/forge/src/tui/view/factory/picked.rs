//! What's picked in the factory page's list, in full: a bot and what it did
//! last, the newest runs or events, and a connection. An automation is
//! drawn by `automations`, what the day used by `usage`.

use super::{connected, counted, doing, usage, work};
use crate::tui::app::App;
use crate::tui::factory::Item;
use crate::tui::log::describe;
use crate::tui::spots::Target;
use crate::tui::view::rows::Row;
use crate::tui::view::text::{cell, clock_seconds, short_count, tail_cut, wrap};
use crate::tui::view::{Theme, automations, avatar};
use forge::automations::near;
use forge::columns::wide;
use forge::text::{clean, one_line};
use forge_proto::{AutomationAction, BotInfo, McpConnect, McpServerInfo, RunSummary};
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::Span;

/// The column a detail's values start in.
const LABEL: usize = 9;
/// The columns a run's or an event's time takes.
const WHEN: usize = 16;

pub(super) fn rows(app: &App, t: &Theme, area: Rect) -> Vec<Row> {
    let width = usize::from(area.width).max(LABEL + 10);
    let height = usize::from(area.height);
    let (top, recent) = match app.factory_item() {
        Item::Automation(name) => {
            let shown = app.automations.shown();
            return match shown.into_iter().find(|a| a.name == name) {
                Some(a) => automations::detail_rows(app, a, t, area),
                None => Vec::new(),
            };
        }
        Item::Usage => return cut(usage::rows(app, t, width), height, t),
        Item::Bot(id) => match app.bots.iter().find(|b| b.id == id) {
            Some(bot) => (about_bot(app, bot, t, width), runs_of(app, bot, t, width)),
            None => return Vec::new(),
        },
        Item::Runs => (
            told(
                t,
                width,
                "runs",
                "Everything bots did, each with its steps.",
            ),
            recent_runs(app, t, width, app.runs.iter(), true),
        ),
        Item::Log => (
            told(t, width, "log", "Every event on a line, to search."),
            newest_events(app, t, width),
        ),
        Item::Connection(id) => match app.connection(&id) {
            Some(server) => (about_connection(server, t, width), Vec::new()),
            None => return Vec::new(),
        },
    };
    automations::fitted(top, recent, height, t)
}

/// `rows` in `height` rows, `…` in the last where they don't fit.
fn cut(mut rows: Vec<Row>, height: usize, t: &Theme) -> Vec<Row> {
    if rows.len() > height {
        rows.truncate(height.saturating_sub(1));
        rows.push(Row::text(0, "…", t.muted));
    }
    rows
}

/// A title, and what it's of in a sentence.
fn told(t: &Theme, width: usize, title: &str, about: &str) -> Vec<Row> {
    let mut rows = vec![Row::text(0, title, t.strong)];
    rows.extend(said(about, width, t.muted));
    rows
}

fn said(text: &str, width: usize, style: Style) -> impl Iterator<Item = Row> {
    let lines = wrap(text, width).into_iter();
    lines.map(move |l| Row::text(0, l, style))
}

/// `label` and what it's of, its lines after the first under its words.
fn labelled(t: &Theme, width: usize, label: &str, text: &str) -> Vec<Row> {
    let lines = wrap(&clean(text), width.saturating_sub(LABEL).max(1));
    let row = |(i, line): (usize, String)| {
        let label = if i == 0 { label } else { "" };
        let label = Span::styled(cell(label, LABEL), t.muted);
        Row::new(0, vec![label, Span::styled(line, t.text)])
    };
    lines.into_iter().enumerate().map(row).collect()
}

fn about_bot(app: &App, bot: &BotInfo, t: &Theme, width: usize) -> Vec<Row> {
    let mut title = avatar::line(app, t, &bot.id);
    title.push(Span::raw(" "));
    title.push(Span::styled(clean(&bot.id), t.strong));
    let mut rows = vec![Row::new(0, title)];
    rows.extend(said(&clean(&bot.description), width, t.muted));
    rows.push(Row::blank());
    let (doing, style) = doing(app, bot, t);
    if !doing.is_empty() {
        let lines = wrap(&doing, width.saturating_sub(LABEL).max(1));
        rows.extend(lines.into_iter().enumerate().map(|(i, line)| {
            let label = if i == 0 { "now" } else { "" };
            let label = Span::styled(cell(label, LABEL), t.muted);
            Row::new(0, vec![label, Span::styled(line, style)])
        }));
    }
    let used = app.factory.used();
    if let Some(used) = used {
        let its = used
            .by_bot
            .iter()
            .find(|by| by.name.as_ref() == Some(&bot.id));
        let today = its.map_or_else(
            || "nothing yet".to_string(),
            |by| {
                let runs = usize::try_from(by.used.runs).unwrap_or(usize::MAX);
                let tokens = short_count(by.used.tokens);
                format!("{tokens} tokens · {}", counted(runs, "run"))
            },
        );
        rows.extend(labelled(t, width, "today", &today));
    }
    let starts = |action: &AutomationAction| match action {
        AutomationAction::Bot { bot: started } => *started == bot.id,
        AutomationAction::Workflow { .. } => false,
    };
    let by = app.automations.shown().into_iter();
    let by = by.filter(|a| starts(&a.action)).map(|a| a.name.as_str());
    let by: Vec<&str> = by.collect();
    if !by.is_empty() {
        rows.extend(labelled(
            t,
            width,
            "started",
            &format!("by {}", by.join(", ")),
        ));
    }
    rows
}

fn runs_of(app: &App, bot: &BotInfo, t: &Theme, width: usize) -> Vec<Row> {
    recent_runs(app, t, width, app.runs_of(&bot.id), false)
}

/// The newest of `runs`, each a click from its steps, by the bot whose it
/// is if they're `anyones`.
fn recent_runs<'a>(
    app: &App,
    t: &Theme,
    width: usize,
    runs: impl Iterator<Item = &'a RunSummary>,
    anyones: bool,
) -> Vec<Row> {
    /// More than any terminal is tall.
    const MOST: usize = 200;
    let now = jiff::Timestamp::now().as_millisecond();
    let mut rows = vec![Row::blank(), Row::text(0, "recent", t.muted)];
    rows.extend(runs.take(MOST).map(|run| {
        let look = forge::glyphs::run(forge::cards::shown(run.status, run.wait_reason));
        let mut words = vec![format!("run #{} {}", run.number, run.status)];
        if anyones {
            words.insert(0, clean(&run.bot));
        }
        if run.card.is_some() {
            words.push(work(app, run));
        }
        if run.tainted {
            words.push("! tainted".into());
        }
        let words = one_line(&words.join(" · "));
        Row::new(
            0,
            vec![
                Span::styled(cell(&near(run.created_at_ms, now), WHEN), t.muted),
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

/// The newest events, once the log has loaded.
fn newest_events(app: &App, t: &Theme, width: usize) -> Vec<Row> {
    const TIME: usize = 10;
    let events = app.log.events.iter().rev();
    let rows = events.map(|e| {
        let at = Span::styled(cell(&clock_seconds(e.ts_ms), TIME), t.muted);
        let what = tail_cut(&describe(e), width.saturating_sub(TIME));
        Row::new(0, vec![at, Span::styled(what, t.text)])
    });
    let mut rows: Vec<Row> = rows.collect();
    if !rows.is_empty() {
        rows.splice(0..0, [Row::blank(), Row::text(0, "recent", t.muted)]);
    }
    rows
}

fn about_connection(server: &McpServerInfo, t: &Theme, width: usize) -> Vec<Row> {
    let (words, style) = connected(server, t);
    let name = clean(&server.id);
    let room = width.saturating_sub(wide(&name));
    let mut rows = vec![Row::new(
        0,
        vec![
            Span::styled(name.clone(), t.strong),
            Span::styled(tail_cut(&format!(" · {words}"), room), style),
        ],
    )];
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
    let tools = tools.map_or_else(|| "not listed yet".into(), |n| counted(n, "tool"));
    rows.extend(labelled(t, width, "offers", &tools));
    let each = match (server.instances.as_str(), server.running) {
        ("per-run", _) => "one of its own for each run",
        (_, true) => "shared by all runs, running now",
        (_, false) => "shared by all runs, started when one needs it",
    };
    rows.extend(labelled(t, width, "runs", each));
    if !server.connected && server.connect != McpConnect::Nothing {
        rows.push(Row::blank());
        let how = format!("Connect it with /connect {name} in the chat, or in the settings.");
        rows.extend(said(&how, width, t.accent));
    }
    rows
}
