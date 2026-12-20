//! The Settings screen's secrets and MCP servers (spec §16.2, §17.2):
//! every secret the factory's bots are granted, one line each, with
//! whether it's set on this Mac, then the factory's MCP servers, with
//! whether each that needs connecting is connected here; under them, the
//! selected line's bots and commands, or what connecting its server takes.
//! A value being typed shows a dot for each character, never the
//! character. The bots and commands a secret is given to, why a server
//! last failed, and the address of a server that needs connecting (where
//! its token or sign-in goes) never fold; the address of one that needs
//! nothing, how it runs and its tools show with details on.

use super::Theme;
use super::rows::Row;
use super::settings::{Page, UNDER, marked};
use super::text::{clock, tail_cut};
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
        "Given to the commands a bot.toml grants them, never to the bots. Values stay on this \
         Mac and are never shown.",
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
        page.line(secret_line(t, s, picked, page.width()), picked);
    }
    if let Some(Item::Secret(s)) = app.secrets.find(line) {
        page.under(detail(app, t, s, page.width()));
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
        "In the factory's mcp/servers.toml; s connects the selected one on this Mac, if it \
         needs something.",
    );
    if app.secrets.servers.is_empty() {
        page.say("No MCP servers yet.", t.muted);
    }
    for s in &app.secrets.servers {
        let picked = *line == Line::Server(s.id.clone());
        page.line(server_line(t, s, picked, page.width()), picked);
    }
    if let Some(Item::Server(s)) = app.secrets.find(line) {
        page.under(server_detail(app, t, s, page.width()));
    }
}

/// One secret: a mark if it's selected, its name, and whether it's set
/// here at the right edge, in the accent while it isn't.
fn secret_line(t: &Theme, s: &SecretInfo, picked: bool, width: usize) -> Row {
    let state = match (s.set, s.last_used_ms) {
        (false, _) => "not set here".to_string(),
        (true, Some(ms)) => format!("set · last given {}", clock(ms)),
        (true, None) => "set · not given yet".to_string(),
    };
    let style = if s.set { t.muted } else { t.accent };
    marked(t, &s.name, &state, style, picked, width)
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

/// One server: a mark if it's selected, its id, and at the right edge what
/// connecting it takes, whether it's connected here, and that it failed.
fn server_line(t: &Theme, s: &McpServerInfo, picked: bool, width: usize) -> Row {
    let mut state = takes(s);
    if connectable(s) {
        state.push_str(if s.connected {
            " · connected"
        } else {
            " · not connected"
        });
    }
    if s.last_error.is_some() {
        state.push_str(" · × failed");
    }
    let style = match (&s.last_error, s.connected) {
        (Some(_), _) => t.bad,
        (None, true) => t.muted,
        (None, false) => t.accent,
    };
    marked(t, &s.id, &state, style, picked, width)
}

/// The selected secret: each bot and the commands it's given to, and the
/// value being typed for it, as dots.
fn detail(app: &App, t: &Theme, s: &SecretInfo, width: usize) -> Vec<Row> {
    let mut rows = Vec::new();
    for used in &s.used_by {
        let text = format!(
            "{} · given to {}",
            clean(&used.bot),
            clean(&used.commands.join(", "))
        );
        rows.push(Row::text(
            UNDER,
            tail_cut(&text, width.saturating_sub(2)),
            t.text,
        ));
    }
    rows.push(Row::text(
        UNDER,
        format!("kept in this Mac's {}", store_name(&s.store)),
        t.muted,
    ));
    let typing = app.secrets.entering.as_ref();
    if let Some(entry) = typing.filter(|e| e.name == s.name && e.server.is_none()) {
        let dots = "•".repeat(entry.value.len().min(MAX_DOTS));
        rows.push(Row::blank());
        rows.push(Row::new(
            UNDER,
            vec![
                Span::styled(format!("{}: ", clean(&s.name)), t.strong),
                Span::styled(dots, t.text),
                Span::styled("▏", t.accent),
            ],
        ));
    }
    if matches!(&app.secrets.deleting, Some(SecretCall::Delete(name)) if *name == s.name) {
        rows.push(Row::blank());
        rows.push(Row::text(
            UNDER,
            format!("Delete this Mac's value for {}?", clean(&s.name)),
            t.strong,
        ));
    }
    rows
}

/// The selected server: what connecting it takes, why it last failed,
/// where it is if it needs connecting (or with details on), and with
/// details on, how it runs and its tools; then the
/// value being typed for it, as dots.
fn server_detail(app: &App, t: &Theme, s: &McpServerInfo, width: usize) -> Vec<Row> {
    let fit = |text: String| tail_cut(&text, width.saturating_sub(2));
    let how = match &s.connect {
        McpConnect::Nothing => "it needs nothing to connect".to_string(),
        McpConnect::SignIn => "s signs you in, in your browser".to_string(),
        McpConnect::Token => "s takes its token".to_string(),
        McpConnect::Values(names) => format!("s takes {}", names.join(", ")),
    };
    let mut rows = vec![Row::text(UNDER, fit(how), t.muted)];
    if let Some(why) = &s.last_error {
        let failed = format!("× it failed: {}", clean(why));
        rows.extend(super::settings::said(&failed, UNDER, width, t.bad));
    }
    let details = app.details.shows(Screen::Settings);
    // `s` gives a connectable server a credential: where it goes is
    // what you approve, so it never folds (ADR 27).
    if details || connectable(s) {
        rows.push(Row::text(UNDER, fit(clean(&s.reach)), t.text));
    }
    if details {
        let tools = s.tools.map_or_else(
            || "tools not listed yet".to_string(),
            |n| format!("{n} tools"),
        );
        let running = if s.running { "running" } else { "not running" };
        rows.push(Row::text(
            UNDER,
            fit(format!("{} · {running} · {tools}", clean(&s.instances))),
            t.muted,
        ));
    }
    let typing = app.secrets.entering.as_ref();
    if let Some(entry) = typing.filter(|e| e.server.as_ref().is_some_and(|c| c.id == s.id)) {
        let dots = "•".repeat(entry.value.len().min(MAX_DOTS));
        rows.push(Row::blank());
        rows.push(Row::new(
            UNDER,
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
        rows.push(Row::text(
            UNDER,
            format!("Disconnect {} on this Mac?", clean(&s.id)),
            t.strong,
        ));
    }
    rows
}

fn store_name(store: &str) -> &str {
    match store {
        "keychain" => "Keychain",
        _ => "Forge home (files only you can read)",
    }
}
