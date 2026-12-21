//! The Settings screen's secrets and MCP servers (spec §16.2, §17.2):
//! every secret the factory's bots are granted, one row each, with
//! whether it's set on this Mac, then the factory's MCP servers, with
//! whether each that needs connecting is connected here; under them, the
//! selected line's bots and commands, or what `⏎` does to connect its
//! server. A value being typed shows a dot for each character, never the
//! character. The bots and commands a secret is given to, why a server
//! last failed, and the address of a server that needs connecting (where
//! its token or sign-in goes) never fold. A server that needs nothing
//! can't be selected: why it failed stays in its row, and with details on
//! its address and how it runs follow there.

use super::Theme;
use super::rows::Row;
use super::settings::{EDGE, Page, Value};
use super::text::clock;
use crate::tui::app::{App, Screen};
use crate::tui::secrets::{Item, SecretCall, connectable};
use crate::tui::settings::lines::Line;
use forge::text::clean;
use forge_proto::{McpConnect, McpServerInfo, SecretInfo};
use ratatui::text::Span;

/// The most dots a value being typed shows.
const MAX_DOTS: usize = 40;

/// The secrets, and under them the selected one's bots and commands.
pub(super) fn secrets(page: &mut Page, app: &App, t: &Theme, line: &Line) {
    page.heading(
        t,
        "Secrets",
        &[
            "Values that commands need, such as an API key. Forge gives one only to the \
           commands a bot.toml grants it, never to the bot; values stay on this Mac and are \
           never shown.",
        ],
    );
    let Some(list) = &app.secrets.list else {
        page.say("Loading the secrets…", t.muted);
        return;
    };
    if list.is_empty() {
        page.say("No bot is granted a secret.", t.strong);
        page.say(
            "Grant one in a bot's bot.toml, under [permissions]: secrets = [{ name = \
             \"STRIPE_TEST_KEY\", commands = [\"npm test\"] }]",
            t.muted,
        );
    }
    for s in list {
        let picked = *line == Line::Secret(s.name.clone());
        page.line(t, &s.name, &[secret_value(t, s)], picked);
    }
    if let Some(Item::Secret(s)) = app.secrets.find(line) {
        let rows = detail(page, app, t, s);
        page.under(rows);
    }
}

/// The servers, once listed with the secrets, and under them what the
/// selected one takes to connect.
pub(super) fn servers(page: &mut Page, app: &App, t: &Theme, line: &Line) {
    if app.secrets.list.is_none() {
        return;
    }
    page.heading(
        t,
        "MCP servers",
        &[
            "Tools from outside Forge that bots can call, listed in the factory's \
           mcp/servers.toml. Some need connecting on this Mac first.",
        ],
    );
    if app.secrets.servers.is_empty() {
        page.say("No MCP servers yet.", t.muted);
    }
    let details = app.details.shows(Screen::Settings);
    for s in &app.secrets.servers {
        if connectable(s) {
            let picked = *line == Line::Server(s.id.clone());
            page.line(t, &s.id, &[server_value(t, s)], picked);
            continue;
        }
        let mut value = vec![match &s.last_error {
            Some(why) => (format!("needs nothing · × failed: {}", clean(why)), t.bad),
            None => ("needs nothing".to_string(), t.muted),
        }];
        if details {
            value.extend([(clean(&s.reach), t.muted), (running(s), t.muted)]);
        }
        page.fixed(t, &s.id, &value);
    }
    if let Some(Item::Server(s)) = app.secrets.find(line) {
        let rows = server_detail(page, app, t, s);
        page.under(rows);
    }
}

/// Whether a secret is set here, in the accent while it isn't.
fn secret_value(t: &Theme, s: &SecretInfo) -> Value {
    match (s.set, s.last_used_ms) {
        (false, _) => ("not set here".to_string(), t.accent),
        (true, Some(ms)) => (format!("set · last given {}", clock(ms)), t.muted),
        (true, None) => ("set · not given yet".to_string(), t.muted),
    }
}

/// What connecting a server takes, in a word or two.
fn takes(s: &McpServerInfo) -> String {
    match &s.connect {
        McpConnect::Nothing => "needs nothing".into(),
        McpConnect::SignIn => "signs in".into(),
        McpConnect::Token => "token".into(),
        McpConnect::Values(names) => names.join(", "),
    }
}

/// What connecting a server takes, whether it's connected here, and that
/// it failed.
fn server_value(t: &Theme, s: &McpServerInfo) -> Value {
    let mut state = takes(s);
    state.push_str(if s.connected {
        " · connected"
    } else {
        " · not connected"
    });
    if s.last_error.is_some() {
        state.push_str(" · × failed");
    }
    let style = match (&s.last_error, s.connected) {
        (Some(_), _) => t.bad,
        (None, true) => t.muted,
        (None, false) => t.accent,
    };
    (state, style)
}

/// How a server runs and how many tools it has.
fn running(s: &McpServerInfo) -> String {
    let tools = s.tools.map_or_else(
        || "tools not listed yet".to_string(),
        |n| format!("{n} tools"),
    );
    let running = if s.running { "running" } else { "not running" };
    format!("{} · {running} · {tools}", clean(&s.instances))
}

/// The selected secret: each bot and the commands it's given to, and the
/// value being typed for it, as dots.
fn detail(page: &Page, app: &App, t: &Theme, s: &SecretInfo) -> Vec<Row> {
    let mut rows = Vec::new();
    for used in &s.used_by {
        let text = format!(
            "{} · given to {}",
            clean(&used.bot),
            clean(&used.commands.join(", "))
        );
        rows.extend(page.said(&text, t.text));
    }
    rows.extend(page.said(
        &format!("kept in this Mac's {}", store_name(&s.store)),
        t.muted,
    ));
    let typing = app.secrets.entering.as_ref();
    if let Some(entry) = typing.filter(|e| e.name == s.name && e.server.is_none()) {
        let dots = "•".repeat(entry.value.len().min(MAX_DOTS));
        rows.push(Row::blank());
        rows.push(Row::new(
            EDGE,
            vec![
                Span::styled(format!("{}: ", clean(&s.name)), t.strong),
                Span::styled(dots, t.text),
                Span::styled("▏", t.accent),
            ],
        ));
    }
    if matches!(&app.secrets.deleting, Some(SecretCall::Delete(name)) if *name == s.name) {
        rows.push(Row::blank());
        let asked = format!("Delete this Mac's value for {}?", clean(&s.name));
        rows.extend(page.said(&asked, t.strong));
    }
    rows
}

/// The selected server, which needs connecting: what `⏎` does, why it
/// last failed, where it is, and with details on how it runs and its
/// tools; then the value being typed for it, as dots.
fn server_detail(page: &Page, app: &App, t: &Theme, s: &McpServerInfo) -> Vec<Row> {
    let how = match &s.connect {
        McpConnect::Nothing => return Vec::new(),
        McpConnect::SignIn => "⏎ signs you in, in your browser.".to_string(),
        McpConnect::Token => "⏎ asks for its token.".to_string(),
        McpConnect::Values(names) => format!("⏎ asks for {}.", clean(&names.join(", "))),
    };
    let mut rows = page.said(&how, t.muted);
    if let Some(why) = &s.last_error {
        rows.extend(page.said(&format!("× it failed: {}", clean(why)), t.bad));
    }
    // ⏎ gives it a credential: where it goes is what you approve, so it
    // never folds (ADR 27).
    rows.extend(page.said(&clean(&s.reach), t.text));
    if app.details.shows(Screen::Settings) {
        rows.extend(page.said(&running(s), t.muted));
    }
    let typing = app.secrets.entering.as_ref();
    if let Some(entry) = typing.filter(|e| e.server.as_ref().is_some_and(|c| c.id == s.id)) {
        let dots = "•".repeat(entry.value.len().min(MAX_DOTS));
        rows.push(Row::blank());
        rows.push(Row::new(
            EDGE,
            vec![
                Span::styled(
                    format!("{} {}: ", clean(&s.id), clean(&entry.name)),
                    t.strong,
                ),
                Span::styled(dots, t.text),
                Span::styled("▏", t.accent),
            ],
        ));
    }
    if matches!(&app.secrets.deleting, Some(SecretCall::Disconnect(id)) if *id == s.id) {
        rows.push(Row::blank());
        let asked = format!("Disconnect {} on this Mac?", clean(&s.id));
        rows.extend(page.said(&asked, t.strong));
    }
    rows
}

fn store_name(store: &str) -> &str {
    match store {
        "keychain" => "Keychain",
        _ => "Forge home (files only you can read)",
    }
}
