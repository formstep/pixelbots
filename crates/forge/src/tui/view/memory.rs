//! A bot's Memory tab (spec §5.3, §17.2): the sidebar, the bot's page tabs
//! `chat · memory`, then its memories, one line each, and what the selected
//! one's line has no room for under them. `!` marks a memory saved after its
//! run read untrusted content. A memory's id, run, tags and use show with the
//! Memory screen's details (spec §17.1); its text and `!` always do.

use super::chat::panes;
use super::chrome::{TAB_GAP, note_tabs, tabs};
use super::rows::{Row, paint, paint_targets};
use super::sidebar::sidebar;
use super::text::{clock, tail_cut, wrap};
use super::{MARGIN, PICKED, ROOMY, Theme, inside};
use crate::tui::app::{App, Screen};
use crate::tui::details::Level;
use crate::tui::spots::{List, Listed, Pane, Target};
use forge::columns::wide;
use forge::text::clean;
use forge_proto::MemoryInfo;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::Span;

/// The most rows the selected memory's text takes.
const TEXT_ROWS: usize = 12;

pub(super) fn memory(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    let [side, rule, main] = panes(app, area);
    if side.width > 0 {
        sidebar(frame, app, t, [side, rule]);
    }
    // The page starts on the row the chat's does.
    let top = u16::from(area.height >= ROOMY);
    let page = Rect {
        y: main.y + top,
        height: main.height.saturating_sub(top),
        ..main
    };
    let width = usize::from(inside(page).width);
    app.spots.pane(main, Pane::List);
    let tab = &app.memory;
    let bot = clean(&tab.bot);
    let (spans, (from, under)) = tabs(&["chat", "memory"], 1, t);
    let chat = Target::Channel(format!("@{}", tab.bot));
    let names = [("chat", chat), ("memory", Target::Screen(Screen::Memory))];
    let tab_rows = Rect {
        height: 2.min(page.height),
        ..inside(page)
    };
    note_tabs(app, tab_rows, 0, TAB_GAP, names);
    let mut rows = vec![
        Row::new(MARGIN, spans),
        Row::new(
            MARGIN,
            vec![
                Span::raw(" ".repeat(from)),
                Span::styled("━".repeat(usize::from(under)), t.accent),
            ],
        ),
    ];
    let Some(list) = &tab.list else {
        let loading = format!("Loading {bot}'s memories…");
        rows.push(Row::text(MARGIN, loading, t.muted));
        paint(frame, page, &rows);
        return;
    };
    let Some(selected) = tab.current() else {
        let empty =
            format!("{bot} saves what it learns as it works. `a` writes a memory for it yourself.");
        let lines = wrap(&empty, width).into_iter();
        rows.extend(lines.map(|line| Row::text(MARGIN, line, t.muted)));
        paint(frame, page, &rows);
        return;
    };
    let order = if tab.least_used {
        "least used first, to prune"
    } else {
        "newest first"
    };
    let level = app.details.level(Screen::Memory);
    // Whose they are, the sidebar says where it shows.
    let whose = (side.width == 0).then(|| bot.clone());
    let count = (level == Level::Details)
        .then(|| format!("{} of at most {} memories", list.count, list.max));
    let about = whose.into_iter().chain(count).chain([order.into()]);
    let about = tail_cut(&about.collect::<Vec<_>>().join(" · "), width);
    rows.push(Row::text(MARGIN, about, t.muted));
    rows.push(Row::blank());
    let full = detail(t, selected, width, level);
    let height = usize::from(page.height);
    let under = full.len() + usize::from(!full.is_empty());
    let left = height.saturating_sub(rows.len() + under).max(1);
    let all = &list.memories;
    let at = all.iter().position(|m| m.id == selected.id).unwrap_or(0);
    let shown = all.len().min(left);
    let start = app.spots.top(List::Memories, at..at + 1, all.len(), shown);
    rows.extend(
        all.iter()
            .skip(start)
            .take(shown)
            .map(|m| line(t, m, m.id == selected.id, page.width, level)),
    );
    if !full.is_empty() {
        rows.push(Row::blank());
        rows.extend(full);
    }
    rows.truncate(height);
    paint_targets(frame, &app.spots, page, &rows);
}

/// A memory's mark, its first line and where it came from, for a line
/// `width` wide, and the columns its words have there.
fn said(m: &MemoryInfo, width: usize, level: Level) -> (&'static str, String, String, usize) {
    let source = match level {
        Level::Details => format!("{} · used {}×", from(m), m.use_count),
        Level::Overview => yours(m).unwrap_or_default().to_string(),
    };
    let source = tail_cut(&source, width / 3);
    let flag = if m.tainted { "! " } else { "" };
    let room = width.saturating_sub(wide(flag) + wide(&source) + 2);
    let first = clean(m.text.lines().next().unwrap_or_default());
    (flag, first, source, room)
}

/// One memory in the list, in a page `across` columns wide: `!` if it's
/// marked, its first line, and where it came from at the right edge: whether
/// it's yours, and with details its run and how often it was used.
fn line(t: &Theme, m: &MemoryInfo, picked: bool, across: u16, level: Level) -> Row {
    let width = usize::from(across.saturating_sub(MARGIN * 2));
    let (flag, first, source, room) = said(m, width, level);
    let text = tail_cut(&first, room);
    let gap = width.saturating_sub(wide(flag) + wide(&text) + wide(&source));
    let row = Row::new(
        MARGIN,
        vec![
            Span::styled(flag, t.accent),
            Span::styled(text, if picked { t.strong } else { t.text }),
            Span::raw(" ".repeat(gap)),
            Span::styled(source, t.muted),
        ],
    )
    .on(Listed::Memory(m.id));
    if picked {
        row.marked(PICKED, t.accent).fill(0, across, t.picked)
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

/// What the selected memory's line doesn't say: its text in full if that's
/// longer, and what its `!` means; with details, its id, its tags and when
/// it was last used too.
fn detail(t: &Theme, m: &MemoryInfo, width: usize, level: Level) -> Vec<Row> {
    let mut rows: Vec<Row> = Vec::new();
    let mut text = Vec::new();
    let (_, first, _, room) = said(m, width, level);
    if m.text.lines().count() > 1 || wide(&first) > room {
        for line in m.text.lines() {
            text.extend(wrap(&clean(line), width));
        }
    }
    if text.len() > TEXT_ROWS {
        text.truncate(TEXT_ROWS);
        if let Some(last) = text.last_mut() {
            *last = format!("{}…", tail_cut(last, width.saturating_sub(1)));
        }
    }
    rows.extend(text.into_iter().map(|l| Row::text(MARGIN, l, t.text)));
    if level == Level::Details {
        let mut about = vec![format!("memory {}", m.id)];
        if !m.tags.is_empty() {
            about.push(clean(&m.tags.join(", ")));
        }
        about.push(match m.last_used_at_ms {
            Some(at) => format!("last used at {}", clock(at)),
            None => "never used yet".into(),
        });
        let about = tail_cut(&about.join(" · "), width);
        rows.push(Row::text(MARGIN, about, t.muted));
    }
    if m.tainted {
        rows.extend(
            wrap(
                "! Saved after its run read untrusted content; a run given it counts as having \
                 read it too.",
                width,
            )
            .into_iter()
            .map(|l| Row::text(MARGIN, l, t.accent)),
        );
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::super::tests::{buffer, screen};
    use super::*;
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
        assert!(shot.contains("developer saves what it learns"), "{shot}");

        app.update(listed(vec![
            memory(1, "Seed the test database first.\nThe suite assumes it."),
            memory(2, "Port 8080 is the staging proxy."),
        ]));
        assert_eq!(app.screen, Screen::Memory);
        let shot = screen(&app, 100, 24);
        for said in [
            "chat  memory",
            "newest first",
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
            "2 of at most 500 memories",
            "memory 1 · db · never used yet",
            "run #12 · used 3×",
        ] {
            assert!(shot.contains(said), "{said}:\n{shot}");
        }
        app.switch_details();

        press(&mut app, KeyCode::Down);
        let shot = screen(&app, 100, 24);
        let said = "! Saved after its run read untrusted content";
        assert!(shot.contains(said), "{shot}");
        // What its mark means never folds.
        assert!(!app.details.shows(Screen::Memory));
        // Small, the list and the selected one still fit.
        let shot = screen(&app, 60, 16);
        assert!(shot.contains("! Saved after its run"), "{shot}");
    }

    /// The picked memory is lit across its pane with the mark in the margin,
    /// as every list's row is, and its `chat` tab goes back to the chat.
    #[test]
    fn a_memory_is_picked_as_in_any_list_and_chat_is_a_click_away() {
        use crate::tui::app::Msg;
        use crate::tui::mouse::tests::click_on;
        let mut app = with_bots();
        app.open_memory("developer");
        app.update(Msg::Resized {
            width: 100,
            height: 24,
        });
        app.update(listed(vec![
            memory(1, "Seed the database."),
            memory(2, "Port 8080."),
        ]));
        let t = Theme::color();
        let shown = buffer(&app, &t, 100, 24);
        let row = |y: u16| (26..100).map(move |x| (x, y));
        let picked = (0..24).find(|y| row(*y).any(|at| shown[at].symbol() == "›"));
        let picked = picked.expect("a picked memory");
        let lit: Vec<u16> = row(picked)
            .filter(|at| Some(shown[*at].bg) == t.picked.bg)
            .map(|(x, _)| x)
            .collect();
        assert_eq!((lit[0], lit.last()), (27, Some(&99)), "edge to edge");
        assert_eq!(shown[(28, picked)].symbol(), "›");
        assert_eq!(shown[(30, picked)].symbol(), "S", "on the text's edge");

        click_on(&mut app, "chat  memory");
        let at = (app.screen, app.current.as_str());
        assert_eq!(at, (Screen::Chat, "@developer"));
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
            "memory 1 · db · never used yet",
            "yours · used 3×",
            "run #12, edited by",
        ] {
            assert!(shot.contains(said), "{said}:\n{shot}");
        }
    }
}
