//! The lists of all the factory has (spec §10.4): its bots, its routines
//! and its connections, a line each, on a page of their own and beside the
//! line that opens it.

use super::{Item, Line, Lines, counted};
use crate::tui::app::{App, Part};
use crate::tui::view::rows::Row;
use crate::tui::view::text::tail_cut;
use crate::tui::view::{Theme, avatar, routines as told};
use forge::cards::WAITS_FOR_CLAUDE;
use forge::columns::wide;
use forge::runs::{waits_for_claude, waits_for_you};
use forge::text::{clean, flowing, one_line};
use forge_proto::{
    BotInfo, BotStatus, McpServerInfo, RoutineAction, RoutineInfo, RoutineSwitch, RunSummary,
};
use ratatui::style::Style;
use ratatui::text::Span;

/// The list that `part` is, `width` columns wide, beside the line that opens
/// it: what each is for. What it's doing and what's wrong with it, the page's
/// first list says, which stands beside this one.
pub(super) fn preview(app: &App, t: &Theme, part: Part, width: u16) -> Vec<Row> {
    let items = app.items_of(part);
    let mut lines = Lines::of(app, t, &items, width, 0);
    if items.is_empty() {
        list(&mut lines, part);
    }
    let columns = told::Columns::of(&app.routines, lines.room(), told::State::Switch);
    for item in items {
        let line = match &item {
            Item::Bot(id) => app.bots.iter().find(|b| b.id == *id).map(|bot| {
                let by = routines_of(app, &bot.id);
                let by = (!by.is_empty()).then(|| format!("routines {}", by.join(", ")));
                let about = about(&lines, bot, lines.room());
                Line {
                    mark: avatar::line(app, t, id),
                    more: by.map(|by| (by, t.muted)),
                    ..Line::new(item.clone(), vec![about])
                }
            }),
            Item::Routine(name) => {
                let a = app.routines.named(name);
                a.map(|a| Line::new(item.clone(), columns.said(a, t)))
            }
            Item::Connection(id) => app.connection(id).map(|server| {
                let reach = tail_cut(&one_line(&server.reach), lines.room());
                Line::new(item.clone(), vec![Span::styled(reach, t.muted)])
            }),
            _ => None,
        };
        if let Some(line) = line {
            lines.line(line);
        }
    }
    lines.list.rows
}

/// The names of the routines that start `bot`.
pub(super) fn routines_of(app: &App, bot: &str) -> Vec<String> {
    let starts = |action: &RoutineAction| match action {
        RoutineAction::Bot { bot: started } => started == bot,
        RoutineAction::Workflow { .. } => false,
    };
    let shown = app.routines.shown().into_iter();
    let by = shown.filter(|a| starts(&a.action));
    by.map(|a| clean(&a.name)).collect()
}

/// What `bot` is for, in `room` columns.
fn about(lines: &Lines<'_>, bot: &BotInfo, room: usize) -> Span<'static> {
    let about = tail_cut(&flowing(&bot.description), room);
    Span::styled(about, lines.t.muted)
}

/// The lines of `part`, one of the three lists.
pub(super) fn list(lines: &mut Lines<'_>, part: Part) {
    match part {
        Part::Bots => bots(lines),
        Part::Routines => routines(lines),
        Part::Connections => connections(lines),
        Part::Overview | Part::Runs | Part::Log => {}
    }
}

fn bots(lines: &mut Lines<'_>) {
    let app = lines.app;
    if app.bots.is_empty() {
        lines.say("No bots yet. Each is a folder in the factory's bots/.");
    }
    for bot in &app.bots {
        let (words, style) = doing(app, bot, lines.t);
        let mut said = Vec::new();
        let mut room = lines.room();
        if !words.is_empty() {
            room = room.saturating_sub(wide(&words) + 3);
            said.push(Span::styled(words, style));
            said.push(Span::styled(" · ", lines.t.muted));
        }
        said.push(about(lines, bot, room));
        lines.line(Line {
            mark: avatar::line(app, lines.t, &bot.id),
            tells_of: Some(bot.id.clone()),
            ..Line::new(Item::Bot(bot.id.clone()), said)
        });
    }
}

/// What a bot is doing in words, and that notes wait for it: nothing for an
/// idle one. What it works on, the page's first list says.
fn doing(app: &App, bot: &BotInfo, t: &Theme) -> (String, Style) {
    let limited = only_waits_for_claude(app, bot);
    let words = match bot.status {
        BotStatus::Waiting if limited => Some(WAITS_FOR_CLAUDE),
        BotStatus::Running => Some("working"),
        BotStatus::Queued => Some("queued"),
        BotStatus::Waiting => Some("asking you"),
        BotStatus::Interrupted => Some("interrupted"),
        BotStatus::Idle => None,
    };
    let notes = usize::try_from(bot.notes).unwrap_or(usize::MAX);
    let notes = (notes > 0).then(|| counted(notes, "note"));
    let said: Vec<String> = words.map(String::from).into_iter().chain(notes).collect();
    let style = if limited {
        t.muted
    } else {
        t.tone(forge::glyphs::bot(bot.status).tone)
    };
    (said.join(" · "), style)
}

/// Whether `bot` waits for your Claude limit, and none of its runs for you.
/// Its status says only that its newest run waits, not for what.
fn only_waits_for_claude(app: &App, bot: &BotInfo) -> bool {
    let newest = bot.run.and_then(|run| app.run_numbered(run));
    let limited = newest.is_some_and(|run| waits_for_claude(run.status, run.wait_reason));
    let asks = |run: &RunSummary| run.bot == bot.id && waits_for_you(run.status, run.wait_reason);
    limited && !app.runs.iter().any(asks)
}

fn routines(lines: &mut Lines<'_>) {
    let tab = &lines.app.routines;
    let shown = tab.shown();
    if tab.list.is_none() && tab.unlisted().is_none() {
        lines.say("Loading the routines…");
    } else if tab.list.is_some() && shown.is_empty() {
        lines.say(
            "No routines yet. Each is a file in the factory's routines/ that says what \
             starts which bot.",
        );
    }
    let state = told::State::At(lines.app.now_ms);
    let columns = told::Columns::of(tab, lines.room(), state);
    for a in shown {
        let line = routine_line(lines, a, columns.said(a, lines.t));
        lines.line(line);
    }
}

/// The line of routine `a`, which says `said` of it, and what came of your
/// last key on it.
pub(super) fn routine_line(lines: &Lines<'_>, a: &RoutineInfo, said: Vec<Span<'static>>) -> Line {
    let t = lines.t;
    let came = lines.app.routines.said_of(&a.name);
    let came = came.map(|said| {
        let (words, style) = told::came_of_it(said, t);
        // The line has its name already.
        let rest = words.strip_prefix(&format!("{} ", clean(&a.name)));
        (rest.map_or_else(|| words.clone(), String::from), style)
    });
    let line = Line {
        more: came,
        ..Line::new(Item::Routine(a.name.clone()), said)
    };
    match a.switch {
        RoutineSwitch::Tripped => line.marked("×", t.bad),
        RoutineSwitch::On | RoutineSwitch::Off => line,
    }
}

fn connections(lines: &mut Lines<'_>) {
    let app = lines.app;
    if app.secrets.servers.is_empty() {
        lines.say("No connections yet. Each is a server in the factory's mcp/servers.toml.");
    }
    for server in &app.secrets.servers {
        let line = connection_line(lines, server);
        lines.line(line);
    }
}

/// The line of a server: whether bots can use it from this Mac. One that's
/// ready is started when a run needs it, as its detail says.
pub(super) fn connection_line(lines: &Lines<'_>, server: &McpServerInfo) -> Line {
    let t = lines.t;
    let line = |words: &str, style| {
        let words = Span::styled(tail_cut(words, lines.room()), style);
        Line::new(Item::Connection(server.id.clone()), vec![words])
    };
    match (&server.last_error, server.connected) {
        (_, false) => line("needs connecting on this Mac", t.accent).marked("!", t.accent),
        _ if lines.app.waits_for_ok(server) => line("asks you", t.accent).marked("◆", t.accent),
        (Some(_), true) => line("failed", t.bad).marked("×", t.bad),
        (None, true) if server.running => line("running", t.muted),
        (None, true) => line("ready", t.muted),
    }
}
