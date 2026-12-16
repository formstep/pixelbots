//! The Secrets page (spec §16.2): the sidebar, then every secret the
//! factory's bots are granted, one line each, with whether it's set on this
//! Mac, then the MCP servers `/connect` gives something, with whether each
//! is connected here; under them, the selected line's bots and commands, or
//! what connecting its server takes. A value being typed shows a dot for
//! each character, never the character.

use super::Theme;
use super::chat::panes;
use super::chrome::vrule;
use super::rows::{Row, paint};
use super::sidebar::sidebar;
use super::text::{clock, tail_cut, wrap};
use crate::tui::app::App;
use crate::tui::secrets::{Item, SecretCall};
use forge::text::clean;
use forge_proto::{McpConnect, McpServerInfo, SecretInfo};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::Span;
use unicode_width::UnicodeWidthStr;

/// Blank columns left and right of the list.
const MARGIN: u16 = 3;
/// The most dots a value being typed shows.
const MAX_DOTS: usize = 40;

pub(super) fn secrets(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    let [side, rule, main] = panes(app, area);
    if side.width > 0 {
        sidebar(frame, app, t, side);
        vrule(frame, t, rule);
    }
    let inner = Rect {
        x: main.x + MARGIN.min(main.width),
        width: main.width.saturating_sub(MARGIN * 2),
        ..main
    };
    let width = usize::from(inner.width);
    let page = &app.secrets;
    let mut rows = vec![Row::blank(), Row::text(0, "Secrets", t.strong)];
    let about = "Given to the commands a bot.toml grants them, never to the bots. Values \
                 stay on this Mac and are never shown.";
    rows.extend(
        wrap(about, width)
            .into_iter()
            .map(|l| Row::text(0, l, t.muted)),
    );
    rows.push(Row::blank());
    let Some(list) = &page.list else {
        rows.push(Row::text(0, "Loading the secrets…", t.muted));
        paint(frame, inner, &rows);
        return;
    };
    let picked = page.picked();
    if list.is_empty() {
        rows.push(Row::text(0, "No bot is granted a secret.", t.strong));
        let how = "Grant one in a bot's bot.toml, under [permissions]: secrets = [{ name = \
                   \"STRIPE_TEST_KEY\", commands = [\"npm test\"] }]";
        rows.extend(
            wrap(how, width)
                .into_iter()
                .map(|l| Row::text(0, l, t.muted)),
        );
    }
    for s in list {
        rows.push(line(t, s, picked == Some(Item::Secret(s)), width));
    }
    if !page.servers.is_empty() {
        rows.push(Row::blank());
        rows.push(Row::text(0, "MCP servers", t.strong));
        for s in &page.servers {
            rows.push(server_line(t, s, picked == Some(Item::Server(s)), width));
        }
    }
    match picked {
        Some(Item::Secret(s)) => {
            rows.push(Row::blank());
            rows.extend(detail(app, t, s, width));
        }
        Some(Item::Server(s)) => {
            rows.push(Row::blank());
            rows.extend(server_detail(app, t, s, width));
        }
        None => {}
    }
    rows.truncate(usize::from(inner.height));
    paint(frame, inner, &rows);
}

/// One secret: a mark if it's selected, its name, and whether it's set
/// here at the right edge.
fn line(t: &Theme, s: &SecretInfo, picked: bool, width: usize) -> Row {
    let state = match (s.set, s.last_used_ms) {
        (false, _) => "not set here".to_string(),
        (true, Some(ms)) => format!("set · last given {}", clock(ms)),
        (true, None) => "set · not given yet".to_string(),
    };
    marked(t, &s.name, state, s.set, picked, width)
}

/// What connecting a server takes, in a word or two.
fn takes(s: &McpServerInfo) -> String {
    match &s.connect {
        McpConnect::Nothing => "nothing".into(),
        McpConnect::SignIn => "signs in".into(),
        McpConnect::Token => "token".into(),
        McpConnect::Values(names) => names.join(", "),
    }
}

/// One server: a mark if it's selected, its id, and what connecting it
/// takes and whether it's connected here at the right edge.
fn server_line(t: &Theme, s: &McpServerInfo, picked: bool, width: usize) -> Row {
    let connected = if s.connected {
        "connected"
    } else {
        "not connected"
    };
    let state = format!("{} · {connected}", takes(s));
    marked(t, &s.id, state, s.connected, picked, width)
}

/// A line of the list: `name`, and `state` at the right edge, in the
/// accent while something is missing.
fn marked(t: &Theme, name: &str, state: String, done: bool, picked: bool, width: usize) -> Row {
    let name = tail_cut(&clean(name), width.saturating_sub(4 + state.width()));
    let gap = width.saturating_sub(2 + name.width() + state.width());
    let (mark, style) = if picked {
        ("› ", t.strong)
    } else {
        ("  ", t.text)
    };
    let state_style = if done { t.muted } else { t.accent };
    Row::new(
        0,
        vec![
            Span::styled(mark, t.accent),
            Span::styled(name, style),
            Span::raw(" ".repeat(gap)),
            Span::styled(state, state_style),
        ],
    )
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
            2,
            tail_cut(&text, width.saturating_sub(2)),
            t.text,
        ));
    }
    rows.push(Row::text(
        2,
        format!("kept in this Mac's {}", store_name(&s.store)),
        t.muted,
    ));
    let typing = app.secrets.entering.as_ref();
    if let Some(entry) = typing.filter(|e| e.name == s.name && e.server.is_none()) {
        let dots = "•".repeat(entry.value.len().min(MAX_DOTS));
        rows.push(Row::blank());
        rows.push(Row::new(
            2,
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
            2,
            format!("Delete this Mac's value for {}?", clean(&s.name)),
            t.strong,
        ));
    }
    rows
}

/// The selected server: where it is, what connecting it takes, and the
/// value being typed for it, as dots.
fn server_detail(app: &App, t: &Theme, s: &McpServerInfo, width: usize) -> Vec<Row> {
    let fit = |text: String| tail_cut(&text, width.saturating_sub(2));
    let how = match &s.connect {
        McpConnect::Nothing => "it needs nothing to connect".to_string(),
        McpConnect::SignIn => "s signs you in, in your browser".to_string(),
        McpConnect::Token => "s takes its token".to_string(),
        McpConnect::Values(names) => format!("s takes {}", names.join(", ")),
    };
    let mut rows = vec![
        Row::text(2, fit(clean(&s.reach)), t.text),
        Row::text(2, fit(how), t.muted),
    ];
    let typing = app.secrets.entering.as_ref();
    if let Some(entry) = typing.filter(|e| e.server.as_ref().is_some_and(|c| c.id == s.id)) {
        let dots = "•".repeat(entry.value.len().min(MAX_DOTS));
        rows.push(Row::blank());
        rows.push(Row::new(
            2,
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
            2,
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
