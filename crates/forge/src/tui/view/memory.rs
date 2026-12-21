//! A bot's Memory tab (spec §5.3, §17.2): the sidebar, the bot's page tabs
//! `chat · memory`, then its memories, one line each, and the selected one
//! in full under them. `!` marks a memory saved after its run read
//! untrusted content. A memory's id, run, tags and use show with the
//! Memory screen's details (spec §17.1); its text and `!` always do.

use super::Theme;
use super::chat::panes;
use super::chrome::tabs;
use super::rows::{Row, paint, paint_targets};
use super::sidebar::sidebar;
use super::text::{clock, tail_cut, wrap};
use crate::tui::app::{App, Screen};
use crate::tui::details::Level;
use crate::tui::spots::{List, Listed, Pane};
use forge::columns::wide;
use forge::text::clean;
use forge_proto::MemoryInfo;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::Span;

/// Blank columns left and right of the page, and of the text inside it:
/// the selected memory is lit across the page, a column past its text.
const MARGIN: u16 = 2;
const PAD: u16 = 1;
/// The most rows the selected memory's text takes.
const TEXT_ROWS: usize = 12;

pub(super) fn memory(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    let [side, rule, main] = panes(app, area);
    if side.width > 0 {
        sidebar(frame, app, t, [side, rule]);
    }
    let inner = Rect {
        x: main.x + MARGIN.min(main.width),
        width: main.width.saturating_sub(MARGIN * 2),
        ..main
    };
    let width = usize::from(inner.width).saturating_sub(usize::from(PAD * 2));
    app.spots.pane(main, Pane::List);
    let tab = &app.memory;
    let bot = clean(&tab.bot);
    let (spans, (from, under)) = tabs(&["chat", "memory"], 1, t);
    let mut rows = vec![
        Row::blank(),
        Row::new(PAD, spans),
        Row::new(
            PAD,
            vec![
                Span::raw(" ".repeat(from)),
                Span::styled("━".repeat(usize::from(under)), t.accent),
            ],
        ),
    ];
    let Some(list) = &tab.list else {
        rows.push(Row::text(
            PAD,
            format!("Loading {bot}'s memories…"),
            t.muted,
        ));
        paint(frame, inner, &rows);
        return;
    };
    let order = if tab.least_used {
        "least used first, to prune"
    } else {
        "newest first"
    };
    rows.push(Row::text(
        PAD,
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
            PAD,
            format!("{bot} has no memories yet."),
            t.strong,
        ));
        rows.push(Row::text(
            PAD,
            "A bot saves what it learns as it works; `a` writes one for it yourself.",
            t.muted,
        ));
        paint(frame, inner, &rows);
        return;
    };
    let level = app.details.level(Screen::Memory);
    let full = detail(app, t, selected, width, level);
    let height = usize::from(inner.height);
    let left = height.saturating_sub(rows.len() + 1 + full.len()).max(1);
    let all = &list.memories;
    let at = all.iter().position(|m| m.id == selected.id).unwrap_or(0);
    let shown = all.len().min(left);
    let start = app.spots.top(List::Memories, at..at + 1, all.len(), shown);
    rows.extend(
        all.iter()
            .skip(start)
            .take(shown)
            .map(|m| line(t, m, m.id == selected.id, width, level)),
    );
    rows.push(Row::blank());
    rows.extend(full);
    rows.truncate(height);
    paint_targets(frame, &app.spots, inner, &rows);
}

/// One memory in the list: a mark if it's selected, `!` if it's marked,
/// its first line, and where it came from at the right edge: whether it's
/// yours, and with details its run and how often it was used.
fn line(t: &Theme, m: &MemoryInfo, picked: bool, width: usize, level: Level) -> Row {
    let source = match level {
        Level::Details => format!("{} · used {}×", from(m), m.use_count),
        Level::Overview => yours(m).unwrap_or_default().to_string(),
    };
    let source = tail_cut(&source, width / 3);
    let room = width.saturating_sub(4 + wide(&source) + 2);
    let first = clean(m.text.lines().next().unwrap_or_default());
    let text = tail_cut(&first, room);
    let gap = width.saturating_sub(4 + wide(&text) + wide(&source));
    let (mark, style) = if picked {
        ("› ", t.strong)
    } else {
        ("  ", t.text)
    };
    let flag = if m.tainted { "! " } else { "  " };
    let row = Row::new(
        PAD,
        vec![
            Span::styled(mark, t.accent),
            Span::styled(flag, t.accent),
            Span::styled(text, style),
            Span::raw(" ".repeat(gap)),
            Span::styled(source, t.muted),
        ],
    )
    .on(Listed::Memory(m.id));
    if picked {
        let across = u16::try_from(width).unwrap_or(u16::MAX) + PAD * 2;
        row.fill(0, across, t.picked)
    } else {
        row
    }
}

/// Where a memory came from, in a few words.
fn from(m: &MemoryInfo) -> String {
    match (m.run, m.by_you) {
        (Some(run), true) => format!("run #{run}, edited by you"),
        (Some(run), false) => format!("run #{run}"),
        (None, _) => "yours".into(),
    }
}

/// Whether you wrote or edited a memory, without its run.
fn yours(m: &MemoryInfo) -> Option<&'static str> {
    match (m.run, m.by_you) {
        (Some(_), true) => Some("edited by you"),
        (Some(_), false) => None,
        (None, _) => Some("yours"),
    }
}

/// The selected memory in full: its text, whether it's yours, what its `!`
/// means, and a delete waiting for `y`; with details, its id, run, tags and
/// use too.
fn detail(app: &App, t: &Theme, m: &MemoryInfo, width: usize, level: Level) -> Vec<Row> {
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
    rows.extend(text.into_iter().map(|l| Row::text(PAD, l, t.text)));
    match level {
        Level::Details => {
            let mut about = vec![format!("memory {}", m.id), from(m)];
            if !m.tags.is_empty() {
                about.push(clean(&m.tags.join(", ")));
            }
            about.push(match m.last_used_at_ms {
                Some(at) => format!("used {}×, last at {}", m.use_count, clock(at)),
                None => "never used yet".into(),
            });
            rows.push(Row::text(PAD, tail_cut(&about.join(" · "), width), t.muted));
        }
        Level::Overview => rows.extend(yours(m).map(|by| Row::text(PAD, by, t.muted))),
    }
    if m.tainted {
        rows.extend(
            wrap(
                "! Saved after its run read untrusted content; a run given it counts as having \
                 read it too.",
                width,
            )
            .into_iter()
            .map(|l| Row::text(PAD, l, t.accent)),
        );
    }
    if app.memory.deleting == Some(m.id) {
        rows.push(Row::text(
            PAD,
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
            "! Port 8080 is the staging proxy.",
            "↑/↓ memories",
        ] {
            assert!(shot.contains(said), "{said}:\n{shot}");
        }
        assert!(!shot.contains("Saved after its run read"), "{shot}");
        // Its id, run, tags and use show with the details.
        for folded in ["memory 1", "run #12", "db", "used 3×", "never used yet"] {
            assert!(!shot.contains(folded), "{folded}:\n{shot}");
        }
        app.switch_details();
        let shot = screen(&app, 100, 24);
        for said in [
            "memory 1 · run #12 · db · never used yet",
            "run #12 · used 3×",
        ] {
            assert!(shot.contains(said), "{said}:\n{shot}");
        }
        app.switch_details();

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
        // What its mark means never folds.
        assert!(!app.details.shows(Screen::Memory));
        // Small, the list and the selected one still fit.
        let shot = screen(&app, 60, 16);
        assert!(shot.contains("Delete memory 2?"), "{shot}");
    }

    /// Without its details a memory still says whether you wrote or edited
    /// it; with them, its run and use too.
    #[test]
    fn whether_a_memory_is_yours_shows_without_the_details() {
        let mut app = with_bots();
        app.open_memory("developer");
        let mut written = memory(1, "Seed the test database first.");
        written.run = None;
        let mut edited = memory(3, "Port 8080 is the staging proxy.");
        edited.by_you = true;
        app.update(listed(vec![written, edited]));
        let shot = screen(&app, 100, 24);
        assert!(shot.contains("edited by you"), "{shot}");
        assert!(shot.contains("yours"), "{shot}");
        assert!(!shot.contains("run #12"), "{shot}");
        app.switch_details();
        let shot = screen(&app, 100, 24);
        for said in [
            "memory 1 · yours · db · never used yet",
            "yours · used 3×",
            "run #12, edited by",
        ] {
            assert!(shot.contains(said), "{said}:\n{shot}");
        }
    }
}
