//! The Secrets page (spec §16.2): the sidebar, then every secret the
//! factory's bots are granted, one line each, with whether it's set on this
//! Mac, and the selected one's bots and commands under them. A value being
//! typed shows a dot for each character, never the character.

use super::Theme;
use super::chat::panes;
use super::chrome::vrule;
use super::rows::{Row, paint};
use super::sidebar::sidebar;
use super::text::{clock, tail_cut, wrap};
use crate::tui::app::App;
use forge::text::clean;
use forge_proto::SecretInfo;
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
    let Some(selected) = page.current() else {
        rows.push(Row::text(0, "No bot is granted a secret.", t.strong));
        let how = "Grant one in a bot's bot.toml, under [permissions]: secrets = [{ name = \
                   \"STRIPE_TEST_KEY\", commands = [\"npm test\"] }]";
        rows.extend(
            wrap(how, width)
                .into_iter()
                .map(|l| Row::text(0, l, t.muted)),
        );
        paint(frame, inner, &rows);
        return;
    };
    for s in list {
        rows.push(line(t, s, s.name == selected.name, width));
    }
    rows.push(Row::blank());
    rows.extend(detail(app, t, selected, width));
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
    let name = tail_cut(&clean(&s.name), width.saturating_sub(4 + state.width()));
    let gap = width.saturating_sub(2 + name.width() + state.width());
    let (mark, style) = if picked {
        ("› ", t.strong)
    } else {
        ("  ", t.text)
    };
    let state_style = if s.set { t.muted } else { t.accent };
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
    if let Some(entry) = app.secrets.entering.as_ref().filter(|e| e.name == s.name) {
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
    if app.secrets.deleting.as_deref() == Some(s.name.as_str()) {
        rows.push(Row::blank());
        rows.push(Row::text(
            2,
            format!("Delete this Mac's value for {}?", clean(&s.name)),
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
