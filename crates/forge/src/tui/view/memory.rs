//! A bot's Memory tab (spec §5.3, §17.2): the sidebar, the bot's page tabs
//! `chat · memory`, then its memories, one line each, and what the selected
//! one's line has no room for under them. `!` marks a memory saved after its
//! run read untrusted content. A memory's id, run, tags and use show with the
//! Memory screen's details (spec §17.1); its text and `!` always do.

use super::chat::panes;
use super::chrome::{TAB_GAP, part, tabs};
use super::panes::{Listing, Shown};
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
use ratatui::layout::{Constraint, Layout, Rect};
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
    let chat = Target::Chat(format!("@{}", tab.bot));
    let tab_rows = Rect {
        height: 2.min(page.height),
        ..inside(page)
    };
    let own = part(tab_rows, 0, wide("chat") + TAB_GAP / 2);
    app.spots.note(own, chat);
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
    let all = &list.memories;
    let at = all.iter().position(|m| m.id == selected.id).unwrap_or(0);
    let lines = all.iter();
    let lines = lines.map(|m| line(t, m, m.id == selected.id, page.width, level));
    let listing = Listing {
        rows: lines.collect(),
        picked: at..at + 1,
        starts: (0..all.len()).collect(),
        ..Listing::unpicked(Vec::new())
    };
    // The page always has a row for the picked line.
    let mut full = detail(t, selected, width, level, &listing.shown(1));
    if !full.is_empty() {
        full.insert(0, Row::blank());
    }
    // Two rows are still to come over the list.
    let height = usize::from(page.height).saturating_sub(rows.len() + 2);
    let shown = height.saturating_sub(full.len()).max(1).min(all.len());
    // Whose they are, the sidebar says where it shows, and how many there
    // are, the list, unless too few of its rows show to count the others.
    let whose = (side.width == 0).then(|| bot.clone());
    let count = match level {
        Level::Details => Some(format!("{} of at most {} memories", list.count, list.max)),
        Level::Overview if shown < all.len() && !listing.counts(shown) => {
            Some(format!("{} memories", list.count))
        }
        Level::Overview => None,
    };
    let about = whose.into_iter().chain(count).chain([order.into()]);
    let about = tail_cut(&about.collect::<Vec<_>>().join(" · "), width);
    rows.push(Row::text(MARGIN, about, t.muted));
    rows.push(Row::blank());
    let rows_of = |n: usize| u16::try_from(n).unwrap_or(u16::MAX);
    let head = rows_of(rows.len()).min(page.height);
    let [head, lines, under] = Layout::vertical([
        Constraint::Length(head),
        Constraint::Length(rows_of(shown).min(page.height - head)),
        Constraint::Min(0),
    ])
    .areas(page);
    paint_targets(frame, &app.spots, head, &rows);
    listing.draw(frame, app, t, List::Memories, lines);
    paint(frame, under, &full);
}

/// Where a memory came from, for the right edge of its line: whether it's
/// yours, and with details its run and how often it was used.
fn source(m: &MemoryInfo, level: Level) -> String {
    match level {
        Level::Details => format!("{} · used {}×", from(m), m.use_count),
        Level::Overview => yours(m).unwrap_or_default().to_string(),
    }
}

/// One memory in the list, in a page `across` columns wide: `!` if it's
/// marked, its first line, and where it came from at the right edge.
fn line(t: &Theme, m: &MemoryInfo, picked: bool, across: u16, level: Level) -> Row {
    let width = usize::from(across.saturating_sub(MARGIN * 2));
    let source = tail_cut(&source(m, level), width / 3);
    let flag = if m.tainted { "! " } else { "" };
    let room = width.saturating_sub(wide(flag) + wide(&source) + 2);
    let text = tail_cut(&first_line(m), room);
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

fn first_line(m: &MemoryInfo) -> String {
    clean(m.text.lines().next().unwrap_or_default())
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

/// What the selected memory's line hasn't `shown` whole: its text, where it
/// came from, and what its `!` means; with details, its id, its tags and when
/// it was last used too.
fn detail(t: &Theme, m: &MemoryInfo, width: usize, level: Level, shown: &Shown) -> Vec<Row> {
    let mut rows: Vec<Row> = Vec::new();
    let mut text = Vec::new();
    if m.text.lines().count() > 1 || !shown.says(&first_line(m)) {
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
    // Before what's only good to know: a small window cuts from the end.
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
    let details = level == Level::Details;
    let mut about = Vec::from_iter(details.then(|| format!("memory {}", m.id)));
    about.extend(Some(source(m, level)).filter(|source| !shown.says(source)));
    if details {
        about.extend((!m.tags.is_empty()).then(|| clean(&m.tags.join(", "))));
        about.push(match m.last_used_at_ms {
            Some(at) => format!("last used at {}", clock(at)),
            None => "never used yet".into(),
        });
    }
    if !about.is_empty() {
        let about = wrap(&about.join(" · "), width).into_iter();
        rows.extend(about.map(|line| Row::text(MARGIN, line, t.muted)));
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

    /// What a memory's `!` means stays in a small window, whatever else there
    /// is to say of it.
    #[test]
    fn a_small_window_keeps_what_a_tainted_memory_means() {
        let mut app = with_bots();
        app.open_memory("developer");
        app.switch_details();
        for (width, height, lines) in [(60, 20, 8), (80, 20, 8), (80, 24, 12)] {
            let mut tainted = memory(2, &["One line of it."].repeat(lines).join("\n"));
            tainted.tainted = true;
            tainted.tags = ["database", "migrations", "staging-proxy", "release"]
                .map(String::from)
                .to_vec();
            app.update(listed(vec![tainted]));
            let shot = screen(&app, width, height);
            let said = "! Saved after its run read untrusted content";
            assert!(shot.contains(said), "{width}×{height}: {shot}");
        }
    }

    #[test]
    fn a_bots_memory_lists_its_notes_and_shows_the_selected_one_in_full() {
        let mut app = with_bots();
        app.open("@developer");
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
        // Whose it is, the sidebar says where there is one.
        for (width, named) in [(100, false), (62, true)] {
            let shot = screen(&app, width, 24);
            let over = shot.contains("developer · newest first");
            assert_eq!(over, named, "{width}: {shot}");
        }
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
        app.open("@developer");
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
        let row = |y: u16| (27..100).map(move |x| (x, y));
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

    /// Memories out of view are counted, by the list where it has the rows
    /// and over it where it hasn't; a list that shows them all isn't.
    #[test]
    fn a_memory_out_of_view_is_never_unsaid() {
        let mut app = with_bots();
        app.update(crate::tui::app::Msg::Resized {
            width: 80,
            height: 24,
        });
        app.open_memory("developer");
        let mut many: Vec<MemoryInfo> = (1..=40)
            .map(|id| memory(id, &format!("Note number {id}.")))
            .collect();
        app.update(listed(many[..2].to_vec()));
        let few = screen(&app, 80, 24);
        assert!(
            !few.contains("2 memories") && !few.contains(" more"),
            "{few}"
        );
        app.update(listed(many.clone()));
        let long = screen(&app, 80, 24);
        assert!(long.contains("↓ ") && long.contains(" more"), "{long}");
        assert!(!long.contains("40 memories"), "{long}");
        // A click on the count goes on to them.
        let first = app.memory.current().map(|m| m.id);
        crate::tui::mouse::tests::click_on(&mut app, " more");
        assert!(app.memory.current().map(|m| m.id) > first);
        for _ in 0..40 {
            press(&mut app, KeyCode::Up);
        }
        assert_eq!(app.memory.current().map(|m| m.id), first);
        many[0].text = ["A line of it."; 12].join("\n");
        app.update(listed(many));
        let cut = screen(&app, 80, 24);
        assert!(cut.contains("40 memories · newest first"), "{cut}");
        assert!(!cut.contains(" more"), "{cut}");
    }

    /// Where a memory's line cuts where it came from, its detail says it.
    #[test]
    fn where_a_memory_came_from_is_said_whole_somewhere() {
        let mut app = with_bots();
        app.open_memory("developer");
        let mut edited = memory(3, "Port 8080 is the staging proxy.");
        edited.by_you = true;
        app.update(listed(vec![edited]));
        app.switch_details();
        let whole = "run #12, edited by you · used 3×";
        for width in [80, 100, 164] {
            let shot = screen(&app, width, 24);
            assert_eq!(shot.matches(whole).count(), 1, "{width}: {shot}");
        }
    }
}
