//! The lists of what the factory has (spec §10.4): its routines and its
//! connections, a line each, on a page of their own and beside the line that
//! opens it.

use super::{Item, Line, Lines};
use crate::tui::app::{App, Part};
use crate::tui::view::rows::Row;
use crate::tui::view::text::{tail_cut, wrap};
use crate::tui::view::{Theme, routines as told};
use forge::text::{clean, one_line};
use forge_proto::{McpServerInfo, RoutineInfo, RoutineSwitch};
use ratatui::text::Span;

/// The list that `part` is, `width` columns wide, beside the line that opens
/// it: what each is for. What it's doing and what's wrong with it, the page's
/// first list says, which stands beside this one.
pub(super) fn preview(app: &App, t: &Theme, part: Part, width: u16) -> Vec<Row> {
    let items = app.items_of(part);
    let mut lines = Lines::of(app, t, &items, width, 0);
    if part == Part::Connections {
        lines.list.rows = unread(&lines);
    }
    if items.is_empty() {
        list(&mut lines, part);
    }
    let columns = told::Columns::of(&app.routines, lines.room(), told::State::Switch);
    for item in items {
        let line = match &item {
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

/// The lines of `part`, one of the two lists.
pub(super) fn list(lines: &mut Lines<'_>, part: Part) {
    match part {
        Part::Routines => routines(lines),
        Part::Connections => connections(lines),
        Part::Overview | Part::Used | Part::Runs | Part::Log => {}
    }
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

/// Why the connections can't be read, over those that were read before.
pub(super) fn unread(lines: &Lines<'_>) -> Vec<Row> {
    let Some(why) = &lines.app.secrets.unlisted else {
        return Vec::new();
    };
    let says = wrap(&format!("× can't be read: {}", clean(why)), lines.inner());
    let rows = says.into_iter();
    rows.map(|l| Row::text(lines.margin, l, lines.t.bad))
        .collect()
}

fn connections(lines: &mut Lines<'_>) {
    let app = lines.app;
    if app.secrets.unlisted.is_none() && app.secrets.list.is_none() {
        lines.say("Loading the connections…");
    } else if app.secrets.unlisted.is_none() && app.secrets.servers.is_empty() {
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
