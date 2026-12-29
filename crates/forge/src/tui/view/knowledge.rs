//! The Knowledge screen (spec §10.2, ADR 55): the documents grouped by what
//! they are, each with who made it and when, or by folder; and the selected
//! one beside them, or under them where the terminal is narrow. A document's
//! path, its run and that it isn't committed yet show with the Knowledge
//! screen's details (spec §17.1).

use super::chrome::{edge, hrule};
use super::links::note_links;
use super::panes::{Listing, Shown};
use super::reading::{Reading, Whole};
use super::rows::{Row, paint, paint_targets};
use super::text::{tail_cut, whole_parts, wrap, wrap_under, wrap_whole};
use super::words::Words;
use super::{BESIDE, MARGIN, PICKED, Theme, inside, list_and_detail};
use crate::tui::app::App;
use crate::tui::details::Level;
use crate::tui::knowledge::{Group, kind_name, placed};
use crate::tui::spots::{List, Listed, Pane};
use forge::columns::wide;
use forge::text::{clean, one_line};
use forge::when::day;
use forge_proto::ArtifactInfo;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Style;
use ratatui::text::Span;
use std::path::Path;

/// The list's width when the document stands beside it.
const LIST: u16 = 64;
/// The widest a document's text runs, so it reads in one sweep on a wide
/// terminal.
const READABLE: usize = 100;
/// The rows a document's head leaves its text, however long its title: what's
/// above it, a line, and what's below.
const TEXT: usize = 3;

pub(super) fn knowledge(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    let tab = &app.knowledge;
    let level = app.details;
    let beside = area.width >= BESIDE;
    let [list, rule, detail] = panes(app, t, area, level);
    if tab.list.is_none() {
        let loading = Row::text(0, "loading…", t.muted);
        paint(frame, inside(list), &[loading]);
    } else {
        let listing = listing(app, t, list.width, level);
        listing.draw(frame, app, t, List::Knowledge, list);
        let read = detail_rows(app, t, detail, level, &listing.shown(list.height));
        paint_targets(frame, &app.spots, detail, &read);
        note_links(app, t, detail, &read);
        app.spots.pane(detail, Pane::Text);
    }
    if beside {
        edge(frame, rule);
    } else if rule.height > 0 {
        hrule(frame, t, rule);
    }
}

/// The list, what stands beside or under it, and the selected document, in
/// the screen's `area`, under a blank row where the terminal is tall.
fn panes(app: &App, t: &Theme, area: Rect, level: Level) -> [Rect; 3] {
    let tab = &app.knowledge;
    let pad = Constraint::Length(u16::from(super::airy(app, area)));
    let [pad, body] = Layout::vertical([pad, Constraint::Min(0)]).areas(area);
    let [list, rule, detail] = if area.width >= BESIDE {
        list_and_detail(area, body, pad.height, LIST)
    } else if tab.list.is_none() {
        [body, Rect::ZERO, Rect::ZERO]
    } else {
        // The list keeps what it needs, up to half; the document goes below.
        let listed = listing(app, t, body.width, level).rows.len();
        let wanted = u16::try_from(listed).unwrap_or(u16::MAX);
        Layout::vertical([
            Constraint::Length(wanted.min(body.height / 2)),
            // Without a list there's nothing to set the text off from.
            Constraint::Length(wanted.min(1)),
            Constraint::Min(0),
        ])
        .areas(body)
    };
    [list, rule, inside(detail)]
}

/// Which rows of the selected document's text show in a Knowledge screen
/// `area` large.
pub(super) fn reading(app: &App, area: Rect) -> Reading {
    let tab = &app.knowledge;
    let (Some(a), Some(Ok(text))) = (tab.current(), tab.text()) else {
        return Whole::new(Vec::new(), Vec::new()).reading(0, 0);
    };
    // Where things are doesn't depend on their colours.
    let t = Theme::plain();
    let level = app.details;
    let [list, _, detail] = panes(app, &t, area, level);
    let shown = listing(app, &t, list.width, level).shown(list.height);
    let head = head_rows(app, a, &t, detail, level, &shown).len();
    let room = usize::from(detail.height).saturating_sub(head);
    let text = text_rows(app, &a.path, text, &t, usize::from(detail.width));
    Whole::new(text, Vec::new()).reading(room, tab.scroll)
}

/// The list, in a pane `width` wide.
fn listing(app: &App, t: &Theme, width: u16, level: Level) -> Listing {
    let tab = &app.knowledge;
    let across = width;
    let width = usize::from(width.saturating_sub(MARGIN * 2));
    let selected = tab.current().map(|a| a.id);
    let mut rows = Vec::new();
    let (mut picked, mut lines) = (0..0, Vec::new());
    let mut item = |rows: &mut Vec<Row>, a: &ArtifactInfo, name: &str| {
        let made = made(app, a, level);
        let own = rows.len()..rows.len() + 1;
        lines.push(own.clone());
        if Some(a.id) == selected {
            picked = own;
            let row = line(name, &made, t.strong, t.muted, width);
            let row = row.marked(PICKED, t.accent).on(Listed::Document(a.id));
            rows.push(row.fill(0, across, t.picked));
        } else {
            let row = line(name, &made, t.text, t.muted, width);
            rows.push(row.on(Listed::Document(a.id)));
        }
    };
    let ordered = tab.ordered();
    if tab.folders {
        let mut folder = None;
        for a in &ordered {
            let (dir, name) = placed(a);
            if folder != Some(dir) {
                folder = Some(dir);
                if !rows.is_empty() {
                    rows.push(Row::blank());
                }
                let dir = tail_cut(&format!("{}/", clean(dir.path)), width);
                rows.push(Row::text(MARGIN, dir, t.strong));
            }
            item(&mut rows, a, name);
        }
    } else {
        for group in Group::ALL {
            let mut mine = ordered.iter().filter(|a| Group::of(a) == group).peekable();
            // Nothing in it: no heading for it.
            if mine.peek().is_none() {
                continue;
            }
            if !rows.is_empty() {
                rows.push(Row::blank());
            }
            rows.push(Row::text(MARGIN, group.name(), t.strong));
            for a in mine {
                item(&mut rows, a, &a.title);
            }
        }
    }
    Listing {
        rows,
        picked,
        lines,
        ..Listing::unpicked(Vec::new())
    }
}

/// One document in the list: its `name`, and `made`, who made it and when, at
/// the right edge: as many of those facts as fit in half of it.
fn line(name: &str, made: &str, style: Style, about: Style, width: usize) -> Row {
    let made = whole_parts(made, width / 2);
    let name = tail_cut(&clean(name), width.saturating_sub(wide(&made) + 2));
    let gap = width.saturating_sub(wide(&name) + wide(&made));
    Row::new(
        MARGIN,
        vec![
            Span::styled(name, style),
            Span::raw(" ".repeat(gap)),
            Span::styled(made, about),
        ],
    )
}

/// Who made a document and when, as far as Forge knows; with details, in which
/// run too, or that its file isn't committed yet.
fn made(app: &App, a: &ArtifactInfo, level: Level) -> String {
    let when = a.at_ms.map(|at| day(at, app.now_ms));
    let mut parts = Vec::from_iter(a.by.as_deref().map(clean));
    if let Some(run) = a.run.filter(|_| level == Level::Details) {
        parts.push(format!("run #{run}"));
    }
    if let Some(when) = when {
        parts.push(when);
    }
    if parts.is_empty() && level == Level::Details {
        return "not committed".into();
    }
    parts.join(" · ")
}

/// The selected document: its head, and its text from where you've read to.
/// What its line in the list has `shown` isn't said again.
fn detail_rows(app: &App, t: &Theme, area: Rect, level: Level, shown: &Shown) -> Vec<Row> {
    let tab = &app.knowledge;
    let width = usize::from(area.width);
    let height = usize::from(area.height);
    let Some(a) = tab.current() else {
        let what =
            "The factory's glossary, its decisions and its specs show here once it has some.";
        let lines = wrap(what, width.min(READABLE));
        return lines
            .into_iter()
            .map(|line| Row::text(0, line, t.muted))
            .collect();
    };
    let mut rows = head_rows(app, a, t, area, level, shown);
    match tab.text() {
        None => rows.push(Row::text(0, "loading…", t.muted)),
        Some(Err(why)) => {
            let why = format!("can't read it: {}", one_line(why));
            let lines = wrap_under("× ", &why, width).into_iter();
            rows.extend(lines.map(|line| Row::text(0, line, t.bad)));
        }
        Some(Ok(text)) => {
            let text = Whole::new(text_rows(app, &a.path, text, t, width), Vec::new());
            let size = (width, height.saturating_sub(rows.len()));
            rows.extend(text.rows(tab.scroll, size, t));
        }
    }
    rows.truncate(height);
    rows
}

/// The text of the file at `path` in rows: what it marks up drawn as in the
/// chat, or as it is when it isn't Markdown. A project's file has its name
/// for a path.
pub(super) fn text_rows(app: &App, path: &str, text: &str, t: &Theme, width: usize) -> Vec<Row> {
    let text = clean(text);
    if Path::new(path).extension().is_none_or(|e| e != "md") {
        let lines = text.lines().flat_map(|l| wrap_whole(&[(l, t.text)], width));
        return lines
            .map(|(line, broken)| Row::line(line).broken(broken))
            .collect();
    }
    let words = Words {
        text: &text,
        links: app.links(&text),
        you: Vec::new(),
        t,
        width: width.clamp(1, READABLE),
    };
    words.file()
}

/// What the selected document is, over its text: its title, then its kind
/// while it's pinned, as else its group says it, and who made it and when,
/// unless its line in the list has `shown` that whole; with details, where it
/// is too.
fn head_rows(
    app: &App,
    a: &ArtifactInfo,
    t: &Theme,
    area: Rect,
    level: Level,
    shown: &Shown,
) -> Vec<Row> {
    let width = usize::from(area.width);
    let most = usize::from(area.height).saturating_sub(TEXT);
    let mut rows: Vec<Row> = wrap(&clean(&a.title), width)
        .into_iter()
        .map(|l| Row::text(0, l, t.strong))
        .collect();
    let kind = kind_name(a.kind).filter(|_| a.pinned);
    let made = Some(made(app, a, level)).filter(|made| !made.is_empty() && !shown.says(made));
    let facts = kind.into_iter().chain(made.as_deref());
    let facts = facts.collect::<Vec<_>>().join(" · ");
    let facts = Some(facts).filter(|facts| !facts.is_empty());
    let place = (level == Level::Details).then(|| clean(&a.path));
    let lines = facts.iter().chain(&place);
    let mut whole: Vec<String> = lines.flat_map(|line| wrap(line, width)).collect();
    if rows.len() + whole.len() + 1 > most {
        let facts = facts.map(|facts| whole_parts(&facts, width));
        let place = place.map(|place| tail_cut(&place, width));
        whole = facts.into_iter().chain(place).collect();
    }
    rows.extend(whole.into_iter().map(|line| Row::text(0, line, t.muted)));
    rows.push(Row::blank());
    rows.truncate(most);
    rows
}

#[cfg(test)]
mod tests {
    use super::super::tests::screen;
    use super::{Theme, text_rows};
    use crate::tui::app::{Focus, Msg, Screen};
    use crate::tui::keys::tests::{press, with_bots};
    use crate::tui::knowledge::KnowledgeMsg;
    use crate::tui::knowledge::tests::knowledge;
    use crate::tui::spots::Target;
    use ratatui::crossterm::event::KeyCode;

    fn on_knowledge() -> crate::tui::app::App {
        let mut app = with_bots();
        app.show(Screen::Knowledge, Focus::Within);
        app
    }

    /// A folder's name is a file's path, which a bot may have made: it's
    /// drawn without the letters of an escape, as the file's name is.
    #[test]
    fn a_folder_is_drawn_clean() {
        let mut app = on_knowledge();
        let mut listed = knowledge();
        listed[0].path = "know\u{1b}[2Jledge/GLOSSARY.md".into();
        app.update(Msg::Knowledge(KnowledgeMsg::Listed(listed)));
        press(&mut app, KeyCode::Char('t'));
        let shot = screen(&app, 80, 24);
        assert!(shot.lines().any(|row| row.trim() == "knowledge/"), "{shot}");
        assert!(!shot.contains("[2J"), "{shot}");
    }

    #[test]
    fn the_last_file_by_folder_hides_no_row_of_a_list_that_fits() {
        let mut app = on_knowledge();
        app.update(Msg::Knowledge(KnowledgeMsg::Listed(knowledge())));
        press(&mut app, KeyCode::Char('t'));
        for _ in 0..3 {
            press(&mut app, KeyCode::Down);
        }
        // Under 110 columns the list gets as many rows as it has.
        let shot = screen(&app, 80, 24);
        let rows: Vec<&str> = shot.lines().map(str::trim).collect();
        let first = rows.iter().position(|row| *row == "knowledge/");
        let picked = rows.iter().position(|row| row.starts_with("› "));
        assert!(first.is_some() && first < picked, "{shot}");
        // The last document is the list's last row: none follows it.
        let next = rows[picked.expect("a selected document") + 1];
        assert!(next.starts_with('─'), "{next}:\n{shot}");
    }

    /// A group's name with nothing under it would take rows from the document
    /// below, and say nothing.
    #[test]
    fn a_group_with_no_documents_isnt_named() {
        let mut app = on_knowledge();
        let mut listed = knowledge();
        for document in &mut listed {
            document.pinned = true;
        }
        app.update(Msg::Knowledge(KnowledgeMsg::Listed(listed)));
        let shot = screen(&app, 80, 24);
        assert!(shot.lines().any(|row| row.trim() == "Pinned"), "{shot}");
        for group in ["Documents", "Decisions", "Specs"] {
            assert!(!shot.contains(group), "{group}:\n{shot}");
        }
        app.update(Msg::Knowledge(KnowledgeMsg::Listed(Vec::new())));
        let shot = screen(&app, 80, 24);
        assert!(shot.contains("its specs show here once it has"), "{shot}");
        assert!(!shot.contains("↑/↓ documents"), "no key of a list: {shot}");
    }

    #[test]
    fn documents_are_grouped_by_what_they_are_with_who_made_them() {
        let mut app = on_knowledge();
        let shot = screen(&app, 164, 40);
        assert_eq!(shot.matches("loading…").count(), 1, "{shot}");
        assert!(!shot.contains("documents…"), "{shot}");
        let mut listed = knowledge();
        listed[1].pinned = true;
        app.update(Msg::Knowledge(KnowledgeMsg::Listed(listed)));
        app.update(Msg::Knowledge(KnowledgeMsg::Shown {
            id: 2,
            text: Ok("# Use SQLite\n\nOne writer thread.".into()),
        }));
        let shot = screen(&app, 164, 40);
        for said in [
            "Pinned",
            "› Use SQLite",
            "Onur · dec 6",
            "Documents",
            "Glossary",
            "Specs",
            "CSV export",
            "decision",
            "One writer thread.",
            "↑/↓ documents",
        ] {
            assert!(shot.contains(said), "{said}:\n{shot}");
        }
        let made = shot.matches("Onur · dec 6").count();
        assert_eq!(made, 3, "once for each document, picked or not: {shot}");
        assert!(
            !shot.contains("Decisions"),
            "its only one is pinned: {shot}"
        );
        // A document's path and its run show with the details.
        for folded in ["run #12", "knowledge/adr/0001-sqlite.md"] {
            assert!(!shot.contains(folded), "{folded}:\n{shot}");
        }
        app.switch_details();
        let shot = screen(&app, 164, 40);
        for said in ["Onur · run #12 · dec 6", "knowledge/adr/0001-sqlite.md"] {
            assert!(shot.contains(said), "{said}:\n{shot}");
        }
        app.switch_details();

        let shot = screen(&app, 164, 40);
        for said in [
            "↑/↓ documents",
            "space unpin",
            "pgup/pgdn read",
            "t by folder",
        ] {
            assert!(shot.contains(said), "{said}:\n{shot}");
        }
        press(&mut app, KeyCode::Char('t'));
        let shot = screen(&app, 164, 40);
        for said in [
            "knowledge/",
            "knowledge/adr/",
            "0001-sqlite.md",
            "t by what",
        ] {
            assert!(shot.contains(said), "{said}:\n{shot}");
        }
    }

    /// What kind of document it is, its group says; under `Pinned` its head
    /// does, but for the glossary, whose title does.
    #[test]
    fn only_a_pinned_documents_head_says_its_kind() {
        use crate::tui::knowledge::tests::of_the_project;
        for (at, kind) in [
            (0, None),
            (1, Some("decision")),
            (2, Some("spec")),
            (3, Some("document")),
            (4, Some("document")),
        ] {
            for pinned in [false, true] {
                let mut listed = knowledge();
                listed.extend(of_the_project("shop"));
                listed[at].pinned = pinned;
                let (id, title) = (listed[at].id, listed[at].title.clone());
                let mut app = on_knowledge();
                app.update(Msg::Knowledge(KnowledgeMsg::Listed(listed)));
                app.pick_document(id);
                let shot = screen(&app, 164, 40);
                // Right of the sidebar and of the list.
                let beside = shot.lines().filter_map(|row| row.rsplit_once('│'));
                let beside = beside.map(|(_, row)| row.trim());
                let beside: Vec<&str> = beside.collect();
                let head = beside.iter().skip_while(|row| row.is_empty());
                let head: Vec<&str> = head.take_while(|row| !row.is_empty()).copied().collect();
                let kind = kind.filter(|_| pinned);
                let wanted = [title.as_str()].into_iter().chain(kind);
                assert_eq!(head, wanted.collect::<Vec<_>>(), "{pinned}: {shot}");
            }
        }
    }

    /// Who made a document and when, its line says, and its head where
    /// that's cut there.
    #[test]
    fn who_made_a_document_is_said_whole_once() {
        let mut app = on_knowledge();
        let mut listed = knowledge();
        listed[0].by = Some("documentation-writer-of-shop".into());
        app.update(Msg::Knowledge(KnowledgeMsg::Listed(listed)));
        let whole = "documentation-writer-of-shop · dec 6";
        for (width, height) in [(110, 30), (164, 40), (80, 24)] {
            let shot = screen(&app, width, height);
            assert_eq!(shot.matches(whole).count(), 1, "{width}: {shot}");
        }
        // It wraps there, rather than being cut again.
        let mut listed = knowledge();
        listed[0].by = Some("documentation-writer-of-the-shop".into());
        app.update(Msg::Knowledge(KnowledgeMsg::Listed(listed)));
        let shot = screen(&app, 110, 30);
        let head = shot.lines().filter_map(|row| row.split_once('│'));
        let head: Vec<&str> = head.flat_map(|(_, row)| row.split_whitespace()).collect();
        let whole = "documentation-writer-of-the-shop · dec 6";
        assert!(head.join(" ").contains(whole), "{shot}");
    }

    /// However long a document's title and path are, a line of its text and
    /// what more there is of it stay in a small window, also further down.
    #[test]
    fn a_documents_head_leaves_room_for_its_text() {
        let mut long = knowledge().remove(0);
        long.title = "how the shop keeps ".repeat(4);
        long.path = format!("knowledge/{}orders.md", "of-the-web-shop/".repeat(5));
        long.by = Some("documentation-writer".into());
        let files = (1..=15).map(|id| forge_proto::ArtifactInfo { id, ..long.clone() });
        let files: Vec<_> = files.collect();
        let text: Vec<String> = (1..=40).map(|n| format!("- line {n} of it")).collect();
        for (width, height) in [(60, 20), (66, 20), (80, 20), (80, 24)] {
            let mut app = on_knowledge();
            app.switch_details();
            app.update(Msg::Resized { width, height });
            app.update(Msg::Knowledge(KnowledgeMsg::Listed(files.clone())));
            app.update(Msg::Knowledge(KnowledgeMsg::Shown {
                id: 1,
                text: Ok(text.join("\n")),
            }));
            let top = screen(&app, width, height);
            assert!(top.contains("• line 1 of it"), "{width}: {top}");
            assert!(top.contains("more lines · pgdn"), "{width}: {top}");
            // Where the path has a row and isn't whole, `…` says so.
            let path = top.lines().find(|row| row.starts_with("   knowledge/"));
            let cut = path.is_some_and(|row| row.ends_with('…'));
            let whole = top.contains("orders.md");
            assert!(path.is_none() || cut || whole, "{width}: {top}");
            press(&mut app, KeyCode::PageDown);
            let down = screen(&app, width, height);
            for said in ["of it\n", "lines above · pgup", "more lines · pgdn"] {
                assert!(down.contains(said), "{said:?} at {width}: {down}");
            }
        }
    }

    /// Documents out of view are counted under those in it, and only then.
    #[test]
    fn a_document_out_of_view_is_counted() {
        use crate::tui::mouse::tests::click_on;
        let mut app = on_knowledge();
        app.update(Msg::Resized {
            width: 80,
            height: 24,
        });
        app.update(Msg::Knowledge(KnowledgeMsg::Listed(knowledge())));
        assert!(!screen(&app, 80, 24).contains(" more"));
        let one = knowledge().remove(1);
        let many = (10..50).map(|id| forge_proto::ArtifactInfo { id, ..one.clone() });
        app.update(Msg::Knowledge(KnowledgeMsg::Listed(many.collect())));
        for (width, height) in [(60, 20), (80, 24), (164, 40)] {
            let shot = screen(&app, width, height);
            assert!(shot.contains("↓ ") && shot.contains(" more"), "{shot}");
        }
        // A click on the count goes on to them, and back.
        let picked = |app: &crate::tui::app::App| app.knowledge.current().map(|a| a.id);
        let first = picked(&app);
        click_on(&mut app, " more");
        assert!(picked(&app) > first);
        for _ in 0..60 {
            press(&mut app, KeyCode::Down);
        }
        let last = picked(&app);
        assert!(screen(&app, 80, 24).contains("↑ "));
        click_on(&mut app, " more");
        assert!(picked(&app) < last);
    }

    #[test]
    fn narrow_the_document_goes_under_the_list_and_reads_on() {
        let mut app = on_knowledge();
        app.update(Msg::Knowledge(KnowledgeMsg::Listed(knowledge())));
        // Explicit hard breaks keep the paging fixture sixty rows long.
        let long = (1..=60).fold(String::new(), |all, n| all + &format!("line {n}  \n"));
        app.update(Msg::Knowledge(KnowledgeMsg::Shown {
            id: 1,
            text: Ok(long),
        }));
        // Its path shows with the details.
        app.switch_details();
        let shot = screen(&app, 90, 26);
        for said in [
            "› Glossary",
            "knowledge/GLOSSARY.md",
            "line 1",
            "more lines · pgdn",
        ] {
            assert!(shot.contains(said), "{said}:\n{shot}");
        }
        press(&mut app, KeyCode::PageDown);
        let shot = screen(&app, 90, 26);
        assert!(shot.contains(" lines above · pgup"), "{shot}");
        assert!(!shot.contains("line 1\n"), "{shot}");
    }

    /// A page goes on by what shows, however little that is.
    #[test]
    fn paging_through_a_document_shows_every_line_on_and_back() {
        const LINES: usize = 60;
        for (width, height) in [(60, 20), (80, 24), (164, 44)] {
            let mut app = on_knowledge();
            app.update(Msg::Resized { width, height });
            app.update(Msg::Knowledge(KnowledgeMsg::Listed(knowledge())));
            let lines: Vec<String> = (1..=LINES).map(|n| format!("- line {n}.")).collect();
            let text = Ok(lines.join("\n"));
            app.update(Msg::Knowledge(KnowledgeMsg::Shown { id: 1, text }));
            for (key, last) in [(KeyCode::PageDown, LINES), (KeyCode::PageUp, 1)] {
                let mut seen = String::new();
                for _ in 0..LINES {
                    seen += &screen(&app, width, height);
                    press(&mut app, key);
                }
                for n in 1..=LINES {
                    assert!(seen.contains(&format!("line {n}.")), "{width}, {key}: {n}");
                }
                let end = screen(&app, width, height);
                assert!(end.contains(&format!("line {last}.")), "{end}");
            }
        }
    }

    /// Without a list there's no rule to set the page off from it.
    #[test]
    fn with_nothing_to_list_the_page_starts_under_the_header() {
        let mut app = on_knowledge();
        app.update(Msg::Knowledge(KnowledgeMsg::Listed(Vec::new())));
        for (width, height) in [(60, 20), (80, 24)] {
            let shot = screen(&app, width, height);
            let row = shot.lines().nth(2).expect("a row under the header's rule");
            assert!(row.starts_with("   The factory's glossary"), "{shot}");
        }
    }

    /// Half a fact says less than none: `run #40` isn't the run's number.
    #[test]
    fn a_line_leaves_out_whole_facts_and_the_head_says_them_all() {
        let mut app = on_knowledge();
        app.update(Msg::Resized {
            width: 60,
            height: 20,
        });
        app.switch_details();
        let mut listed = knowledge();
        listed[1].by = Some("domain-expert".into());
        listed[1].run = Some(401);
        app.update(Msg::Knowledge(KnowledgeMsg::Listed(listed)));
        app.pick_document(2);
        let shot = screen(&app, 60, 20);
        assert!(shot.contains("domain-expert · run #401\n"), "{shot}");
        assert!(shot.contains("domain-expert · run #401 · dec 6"), "{shot}");
        assert!(!shot.contains("·…"), "{shot}");
    }

    /// A document nobody committed yet shows its title and text; that it
    /// isn't committed, and where it is, show with the details.
    #[test]
    fn that_a_document_isnt_committed_shows_with_the_details() {
        let mut app = on_knowledge();
        let mut listed = knowledge();
        listed[0].by = None;
        listed[0].at_ms = None;
        app.update(Msg::Knowledge(KnowledgeMsg::Listed(listed)));
        app.update(Msg::Knowledge(KnowledgeMsg::Shown {
            id: 1,
            text: Ok("CSV: comma-separated values.".into()),
        }));
        let shot = screen(&app, 164, 40);
        for said in ["› Glossary", "CSV: comma-separated values."] {
            assert!(shot.contains(said), "{said}:\n{shot}");
        }
        assert!(!shot.contains("glossary"), "its title says it: {shot}");
        for folded in ["not committed", "knowledge/GLOSSARY.md"] {
            assert!(!shot.contains(folded), "{folded}:\n{shot}");
        }
        app.switch_details();
        let shot = screen(&app, 164, 40);
        for said in ["not committed", "knowledge/GLOSSARY.md"] {
            assert_eq!(shot.matches(said).count(), 1, "{said}:\n{shot}");
        }
    }

    #[test]
    fn a_document_that_cant_be_read_says_why() {
        let mut app = on_knowledge();
        app.update(Msg::Knowledge(KnowledgeMsg::Listed(knowledge())));
        app.update(Msg::Knowledge(KnowledgeMsg::Shown {
            id: 1,
            text: Err("it isn't text".into()),
        }));
        let shot = screen(&app, 120, 30);
        assert!(shot.contains("× can't read it: it isn't text"), "{shot}");
        app.update(Msg::Knowledge(KnowledgeMsg::Listed(Vec::new())));
        let shot = screen(&app, 120, 30);
        assert!(shot.contains("The factory's glossary, its"), "{shot}");
    }

    #[test]
    fn text_files_keep_their_marks_and_only_md_files_are_read() {
        let app = on_knowledge();
        let source = "# heading\n**literal**  `ticks`\n- item\n```sh\n  cargo test\n```";
        for t in [Theme::color(), Theme::plain()] {
            let rows = text_rows(&app, "run.txt", source, &t, 80);
            let shown: Vec<_> = rows.iter().map(|row| row.line.to_string()).collect();
            assert_eq!(shown, source.lines().collect::<Vec<_>>());
            assert!(
                rows.iter()
                    .flat_map(|r| &r.line.spans)
                    .all(|s| s.style == t.text)
            );
            // ADR 55 has no file kind. Even a log.md is Markdown, by its ending.
            let rows = text_rows(&app, "log.md", source, &t, 80);
            let shown = rows
                .iter()
                .map(|row| row.line.to_string())
                .collect::<Vec<_>>()
                .join("\n");
            assert!(!shown.contains("**") && !shown.contains("```"), "{shown}");
        }
    }

    #[test]
    fn only_markdown_files_join_source_lines_and_links_keep_their_places() {
        use crate::tui::markup::Reply;
        use crate::tui::view::words::Words;
        let mut app = on_knowledge();
        let mut board = crate::tui::board::tests::board();
        board.project = "shop".into();
        app.update(Msg::Board(crate::tui::board::BoardMsg::Loaded(board)));
        let source = "Read **#61**\nand the second line.\n\n- item\n  continued";
        let t = Theme::color();
        let rows = text_rows(&app, "notes.md", source, &t, 80);
        let shown: Vec<_> = rows.iter().map(|row| row.line.to_string()).collect();
        assert_eq!(
            shown,
            ["Read #61 and the second line.", "", "• item continued"]
        );
        let linked = rows
            .iter()
            .flat_map(|r| &r.line.spans)
            .filter(|s| {
                s.style
                    .add_modifier
                    .contains(ratatui::style::Modifier::UNDERLINED)
            })
            .map(|s| s.content.as_ref())
            .collect::<Vec<_>>();
        assert_eq!(linked, ["#61"]);
        let rows = text_rows(&app, "notes.txt", source, &t, 80);
        assert_eq!(
            rows.iter()
                .map(|row| row.line.to_string())
                .collect::<Vec<_>>(),
            source.lines().collect::<Vec<_>>()
        );
        let words = Words {
            text: source,
            links: app.links(source),
            you: Vec::new(),
            t: &t,
            width: 80,
        };
        for rows in [words.page(), words.yours(), words.bots(Reply::Whole)] {
            assert_eq!(
                rows.len(),
                5,
                "chats, cards, memories and About stay unjoined"
            );
        }
    }

    /// What a Markdown file marks up is drawn; any other file is as it is.
    #[test]
    fn a_markdown_file_is_drawn_and_another_is_as_written() {
        let mut app = on_knowledge();
        app.update(Msg::Resized {
            width: 164,
            height: 40,
        });
        app.update(Msg::Knowledge(KnowledgeMsg::Listed(knowledge())));
        let text = "# Orders\n\nAn **order** is `paid`.\n";
        app.update(Msg::Knowledge(KnowledgeMsg::Shown {
            id: 1,
            text: Ok(text.into()),
        }));
        let shown = screen(&app, 164, 40);
        assert!(shown.contains("An order is `paid`."), "{shown}");
        assert!(!shown.contains("# Orders"), "{shown}");
        // A card it names opens, as one in a message does.
        let mut board = crate::tui::board::tests::board();
        board.project = "shop".into();
        app.update(Msg::Board(crate::tui::board::BoardMsg::Loaded(board)));
        app.update(Msg::Knowledge(KnowledgeMsg::Shown {
            id: 1,
            text: Ok("See #61.".into()),
        }));
        let shown = screen(&app, 164, 40);
        let y = shown.lines().position(|row| row.contains("See #61."));
        let at = (103, u16::try_from(y.expect("its text")).expect("a row"));
        assert_eq!(app.spots.at(at.into()), Some(Target::Link(61)), "{shown}");
        app.update(Msg::Knowledge(KnowledgeMsg::Shown {
            id: 1,
            text: Ok(text.into()),
        }));
        for a in app.knowledge.list.iter_mut().flatten() {
            a.path = "knowledge/orders.toml".into();
        }
        let shown = screen(&app, 164, 40);
        assert!(shown.contains("# Orders"), "{shown}");
        assert!(shown.contains("An **order** is `paid`."), "{shown}");
    }
}
