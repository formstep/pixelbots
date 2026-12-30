//! The Settings screen's secrets and MCP servers (spec §16.2, §17.2):
//! every secret the factory's bots are granted, one row each, with
//! whether it's set on this Mac and which bots it's for, then each MCP
//! server that needs connecting, with whether it's connected here. Under
//! them the selected line says what matters before you give Forge a value:
//! which bot's commands get a secret, or where a server's token or sign-in
//! goes, whole and always (ADR 27), and why it last failed. Why what you
//! asked for a line wasn't done stands on it. A value being typed shows a
//! dot for each character, never the character, and only then it's said
//! where values are kept. A server that needs nothing isn't here:
//! the factory page has it, and how each one runs.

use super::Theme;
use super::rows::Row;
use super::settings::{EDGE, Page, Value};
use crate::tui::app::App;
use crate::tui::secrets::{Entry, Item};
use crate::tui::settings::lines::Line;
use forge::text::{clean, one_line};
use forge::when::near;
use forge_proto::{McpServerInfo, SecretInfo};
use ratatui::text::Span;

/// The most dots a value being typed shows.
const MAX_DOTS: usize = 40;

/// Why neither could be listed the last time, over what was listed before.
pub(super) fn unlisted(page: &mut Page, app: &App, t: &Theme) {
    if let Some(why) = &app.secrets.unlisted {
        page.heading(t, "Secrets and servers");
        page.say(&format!("× can't be read: {}", clean(why)), t.bad);
    }
}

/// The secrets, and under them who gets the selected one.
pub(super) fn secrets(page: &mut Page, app: &App, t: &Theme, line: &Line) {
    let list = app.secrets.secrets();
    if list.is_empty() {
        return;
    }
    page.heading(t, "Secrets");
    for s in list {
        let line = Line::Secret(s.name.clone());
        let value = [Some(secret_value(app, t, s)), failure(app, t, &line)];
        page.line(
            t,
            &line,
            &s.name,
            &value.into_iter().flatten().collect::<Vec<_>>(),
        );
    }
    if let Some(Item::Secret(s)) = app.secrets.find(line) {
        let rows = detail(page, app, t, s);
        page.under(rows);
    }
}

/// The servers that need connecting, and under them where the selected one
/// is.
pub(super) fn servers(page: &mut Page, app: &App, t: &Theme, line: &Line) {
    let mut servers = app.secrets.to_connect().peekable();
    if servers.peek().is_none() {
        return;
    }
    page.heading(t, "MCP servers");
    for s in servers {
        let line = Line::Server(s.id.clone());
        let value = match failure(app, t, &line) {
            // Its own word for that is of a try before this one.
            Some(failure) => vec![connected(t, s), failure],
            None => vec![server_value(t, s)],
        };
        page.line(t, &line, &s.id, &value);
    }
    if let Some(Item::Server(s)) = app.secrets.find(line) {
        let rows = server_detail(page, app, t, s);
        page.under(rows);
    }
}

/// Why what you last asked for `line` wasn't done, under what it says now.
pub(super) fn failure(app: &App, t: &Theme, line: &Line) -> Option<Value> {
    let why = app.secrets.failed(line)?;
    Some((format!("× {why}"), t.bad))
}

/// Whether a secret is set here, which bots it's for and when a command
/// was last given it; in the accent while it isn't set.
fn secret_value(app: &App, t: &Theme, s: &SecretInfo) -> Value {
    let bots: Vec<String> = s.used_by.iter().map(|used| one_line(&used.bot)).collect();
    let bots = format!("for {}", bots.join(", "));
    if !s.set {
        return (format!("not set here · {bots}"), t.accent);
    }
    let given = match s.last_used_ms {
        Some(ms) => format!("last given {}", near(ms, app.now_ms)),
        None => "not given yet".into(),
    };
    (format!("set · {bots} · {given}"), t.muted)
}

/// Whether a server is connected here, and that it failed: `×` and its word
/// are one status, which no row's end parts.
fn server_value(t: &Theme, s: &McpServerInfo) -> Value {
    let (state, style) = connected(t, s);
    match &s.last_error {
        Some(_) => (format!("{state} · ×\u{a0}failed"), t.bad),
        None => (state, style),
    }
}

fn connected(t: &Theme, s: &McpServerInfo) -> Value {
    if s.connected {
        ("connected".into(), t.muted)
    } else {
        ("needs connecting".into(), t.accent)
    }
}

/// The selected secret: every command that gets it, and while you type its
/// value where that's kept, and the value as dots.
fn detail(page: &Page, app: &App, t: &Theme, s: &SecretInfo) -> Vec<Row> {
    let typing = app.secrets.entering.as_ref();
    let typing = typing.filter(|e| e.name == s.name && e.server.is_none());
    let mut rows = Vec::new();
    if typing.is_some() {
        let kept = format!("Kept in {} and never shown.", store_name(&s.store));
        rows.extend(page.said(&kept, t.muted));
    }
    for said in who_gets_it(s) {
        rows.extend(page.said(&said, t.text));
    }
    if let Some(entry) = typing {
        rows.extend(typed(&clean(&s.name), entry, t));
    }
    rows
}

/// Every bot's commands that are given `s`: one in a sentence, more in a
/// row each. A rule for more than one command (`npm run …`) is a row too:
/// in a sentence it would read as cut short.
fn who_gets_it(s: &SecretInfo) -> Vec<String> {
    let each = s.used_by.iter().flat_map(|used| {
        let commands = used.commands.iter();
        commands.map(|command| (one_line(&used.bot), one_line(command)))
    });
    let each: Vec<(String, String)> = each.collect();
    if let [(bot, command)] = each.as_slice()
        && !command.ends_with('…')
    {
        return vec![format!("Only {bot}'s {command} gets it.")];
    }
    let rows = each
        .iter()
        .map(|(bot, command)| format!("{bot} · {command}"));
    std::iter::once("Only these get it:".to_string())
        .chain(rows)
        .collect()
}

/// The selected server: why it last failed, unless its line says why your
/// newer try did, and where it is; then the value being typed for it, as dots.
fn server_detail(page: &Page, app: &App, t: &Theme, s: &McpServerInfo) -> Vec<Row> {
    let mut rows = Vec::new();
    let newer = app.secrets.failed(&Line::Server(s.id.clone()));
    if let Some(why) = s.last_error.as_ref().filter(|_| newer.is_none()) {
        rows.extend(page.said(&format!("× failed: {}", clean(why)), t.bad));
    }
    // ⏎ gives it a credential: where it goes is what you approve, so it
    // always shows (ADR 27).
    rows.extend(page.said(&clean(&s.reach), t.text));
    let typing = app.secrets.entering.as_ref();
    if let Some(entry) = typing.filter(|e| e.server.as_ref().is_some_and(|c| c.id == s.id)) {
        let name = format!("{} {}", clean(&s.id), clean(&entry.name));
        rows.extend(typed(&name, entry, t));
    }
    rows
}

/// The value being typed for `name`, as dots after a blank row.
fn typed(name: &str, entry: &Entry, t: &Theme) -> [Row; 2] {
    let dots = "•".repeat(entry.value.len().min(MAX_DOTS));
    let spans = vec![
        Span::styled(format!("{name}: "), t.strong),
        Span::styled(dots, t.text),
        Span::styled("▏", t.accent),
    ];
    [Row::blank(), Row::new(EDGE, spans)]
}

fn store_name(store: &str) -> &str {
    match store {
        "keychain" => "this Mac's Keychain",
        _ => "Forge home (files only you can read)",
    }
}
