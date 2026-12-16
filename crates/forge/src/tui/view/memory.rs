//! A bot's Memory tab (spec §5.3, §17.2): the sidebar, the bot's page tabs
//! `chat · memory`, then its memories, one line each, and the selected one
//! in full under them. `!` marks a memory saved after its run read
//! untrusted content.

use super::Theme;
use super::chat::panes;
use super::chrome::{tabs, vrule};
use super::rows::{Row, paint};
use super::sidebar::sidebar;
use super::text::{clock, tail_cut, wrap};
use crate::tui::app::App;
use forge::text::clean;
use forge_proto::MemoryInfo;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::Span;
use unicode_width::UnicodeWidthStr;

/// Blank columns left and right of the list.
const MARGIN: u16 = 3;
/// The most rows the selected memory's text takes.
const TEXT_ROWS: usize = 12;

pub(super) fn memory(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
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
    let tab = &app.memory;
    let bot = clean(&tab.bot);
    let (spans, (from, under)) = tabs(&["chat", "memory"], 1, t);
    let mut rows = vec![
        Row::blank(),
        Row::new(0, spans),
        Row::new(
            0,
            vec![
                Span::raw(" ".repeat(from)),
                Span::styled("━".repeat(usize::from(under)), t.accent),
            ],
        ),
    ];
    let Some(list) = &tab.list else {
        rows.push(Row::text(0, format!("Loading {bot}'s memories…"), t.muted));
        paint(frame, inner, &rows);
        return;
    };
    let order = if tab.least_used {
        "least used first, to prune"
    } else {
        "newest first"
    };
    rows.push(Row::text(
        0,
        tail_cut(
            &format!(
                "{bot} keeps {} of at most {} memories · {order}",
                list.count, list.max
            ),
            width,
        ),
        t.muted,
    ));
    rows.push(Row::blank());
    let Some(selected) = tab.current() else {
        rows.push(Row::text(
            0,
            format!("{bot} has no memories yet."),
            t.strong,
        ));
        rows.push(Row::text(
            0,
            "A bot saves what it learns as it works; `a` writes one for it yourself.",
            t.muted,
        ));
        paint(frame, inner, &rows);
        return;
    };
    let full = detail(app, t, selected, width);
    let height = usize::from(inner.height);
    let left = height.saturating_sub(rows.len() + 1 + full.len()).max(1);
    let all = &list.memories;
    let at = all.iter().position(|m| m.id == selected.id).unwrap_or(0);
    let shown = all.len().min(left);
    let start = (at + 1).saturating_sub(shown).min(all.len() - shown);
    rows.extend(
        all.iter()
            .skip(start)
            .take(shown)
            .map(|m| line(t, m, m.id == selected.id, width)),
    );
    rows.push(Row::blank());
    rows.extend(full);
    rows.truncate(height);
    paint(frame, inner, &rows);
}

/// One memory in the list: a mark if it's selected, `!` if it's marked,
/// its first line, and where it came from at the right edge.
fn line(t: &Theme, m: &MemoryInfo, picked: bool, width: usize) -> Row {
    let source = tail_cut(&format!("{} · used {}×", from(m), m.use_count), width / 3);
    let room = width.saturating_sub(4 + source.width() + 2);
    let first = clean(m.text.lines().next().unwrap_or_default());
    let text = tail_cut(&first, room);
    let gap = width.saturating_sub(4 + text.width() + source.width());
    let (mark, style) = if picked {
        ("› ", t.strong)
    } else {
        ("  ", t.text)
    };
    let flag = if m.tainted { "! " } else { "  " };
    Row::new(
        0,
        vec![
            Span::styled(mark, t.accent),
            Span::styled(flag, t.accent),
            Span::styled(text, style),
            Span::raw(" ".repeat(gap)),
            Span::styled(source, t.muted),
        ],
    )
}

/// Where a memory came from, in a few words.
fn from(m: &MemoryInfo) -> String {
    match (m.run, m.by_you) {
        (Some(run), true) => format!("run #{run}, edited by you"),
        (Some(run), false) => format!("run #{run}"),
        (None, _) => "yours".into(),
    }
}

/// The selected memory in full: its text, then where it came from, its
/// tags and use, what its `!` means, and a delete waiting for `y`.
fn detail(app: &App, t: &Theme, m: &MemoryInfo, width: usize) -> Vec<Row> {
    let mut rows: Vec<Row> = Vec::new();
    let mut text = Vec::new();
    for line in m.text.lines() {
        text.extend(wrap(&clean(line), width));
    }
    if text.len() > TEXT_ROWS {
        text.truncate(TEXT_ROWS);
        if let Some(last) = text.last_mut() {
            *last = format!("{}…", tail_cut(last, width.saturating_sub(1)));
        }
    }
    rows.extend(text.into_iter().map(|l| Row::text(0, l, t.text)));
    let mut about = vec![format!("memory {}", m.id), from(m)];
    if !m.tags.is_empty() {
        about.push(clean(&m.tags.join(", ")));
    }
    about.push(match m.last_used_at_ms {
        Some(at) => format!("used {}×, last at {}", m.use_count, clock(at)),
        None => "never used yet".into(),
    });
    rows.push(Row::text(0, tail_cut(&about.join(" · "), width), t.muted));
    if m.tainted {
        rows.extend(
            wrap(
                "! Saved after its run read untrusted content; a run given it counts as having \
                 read it too.",
                width,
            )
            .into_iter()
            .map(|l| Row::text(0, l, t.accent)),
        );
    }
    if app.memory.deleting == Some(m.id) {
        rows.push(Row::text(
            0,
            tail_cut(
                &format!(
                    "Delete memory {}? y deletes it; any other key keeps it.",
                    m.id
                ),
                width,
            ),
            t.strong,
        ));
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::super::tests::screen;
    use crate::tui::app::Screen;
    use crate::tui::keys::tests::{press, with_bots};
    use crate::tui::memory::tests::{listed, memory};
    use ratatui::crossterm::event::KeyCode;

    #[test]
    fn a_bots_memory_lists_its_notes_and_shows_the_selected_one_in_full() {
        let mut app = with_bots();
        app.open_memory("developer");
        let shot = screen(&app, 100, 24);
        assert!(shot.contains("Loading developer's memories…"), "{shot}");
        app.update(listed(Vec::new()));
        let shot = screen(&app, 100, 24);
        assert!(shot.contains("developer has no memories yet."), "{shot}");

        app.update(listed(vec![
            memory(1, "Seed the test database first.\nThe suite assumes it."),
            memory(2, "Port 8080 is the staging proxy."),
        ]));
        assert_eq!(app.screen, Screen::Memory);
        let shot = screen(&app, 100, 24);
        for said in [
            "chat  memory",
            "developer keeps 2 of at most 500 memories · newest first",
            "› ",
            "Seed the test database first.",
            "The suite assumes it.",
            "memory 1 · run #12 · db · never used yet",
            "! Port 8080 is the staging proxy.",
            "run #12 · used 3×",
            "↑/↓ memories",
        ] {
            assert!(shot.contains(said), "{said}:\n{shot}");
        }
        assert!(!shot.contains("Saved after its run read"), "{shot}");

        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Char('d'));
        let shot = screen(&app, 100, 24);
        for said in [
            "! Saved after its run read untrusted content",
            "Delete memory 2? y deletes it; any other key keeps it.",
            "y delete it",
        ] {
            assert!(shot.contains(said), "{said}:\n{shot}");
        }
        // Small, the list and the selected one still fit.
        let shot = screen(&app, 60, 16);
        assert!(shot.contains("Delete memory 2?"), "{shot}");
    }
}
