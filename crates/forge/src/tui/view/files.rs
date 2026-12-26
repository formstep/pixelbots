//! The Files screen (spec §10.2, mockup `Files`): the files grouped by what
//! they are, each with who made it and when, or by folder; and the
//! selected one beside them, or under them where the terminal is narrow.
//! A file's path, its run and that it isn't committed yet show with the
//! Files screen's details (spec §17.1).

use super::chrome::{edge, hrule};
use super::links::note_links;
use super::panes::{Listing, Shown};
use super::rows::{Row, paint, paint_targets};
use super::text::{tail_cut, wrap, wrap_whole};
use super::words::Words;
use super::{BESIDE, MARGIN, PICKED, Theme, inside, list_and_detail};
use crate::tui::app::{App, Screen};
use crate::tui::details::Level;
use crate::tui::files::{Collection, kind_name};
use crate::tui::spots::{List, Listed, Pane, Target};
use crate::tui::wheel;
use forge::columns::wide;
use forge::text::clean;
use forge::when::day;
use forge_proto::ArtifactInfo;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Style;
use ratatui::text::Span;
use std::path::Path;

/// The list's width when the file stands beside it.
const LIST: u16 = 64;
/// The widest a file's text runs, so it reads in one sweep on a wide
/// terminal.
const READABLE: usize = 100;
/// The rows a file's head leaves its text, however long its title: what's
/// above it, a line, and what's below.
const TEXT: usize = 3;

pub(super) fn files(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    let tab = &app.files;
    let level = app.details.level(Screen::Files);
    let beside = area.width >= BESIDE;
    let [list, rule, detail] = panes(app, t, area, level);
    if tab.list.is_none() {
        let loading = Row::text(0, "Loading the files…", t.muted);
        paint(frame, inside(list), &[loading]);
    } else {
        let listing = listing(app, t, list.width, level);
        listing.draw(frame, app, t, List::Files, list);
        let read = detail_rows(app, t, detail, level, &listing.shown(list.height));
        paint_targets(frame, &app.spots, detail, &read);
        note_links(app, t, detail, &read);
        app.spots.pane(detail, Pane::Text);
    }
    if beside {
        edge(frame, rule);
    } else if tab.list.is_some() {
        hrule(frame, t, rule);
    }
}

/// The list, what stands beside or under it, and the selected file, in
/// the screen's `area`, under a blank row where the terminal is tall.
fn panes(app: &App, t: &Theme, area: Rect, level: Level) -> [Rect; 3] {
    let tab = &app.files;
    let pad = Constraint::Length(u16::from(super::roomy(app, area)));
    let [pad, body] = Layout::vertical([pad, Constraint::Min(0)]).areas(area);
    let [list, rule, detail] = if area.width >= BESIDE {
        list_and_detail(area, body, pad.height, LIST)
    } else if tab.list.is_none() {
        [body, Rect::ZERO, Rect::ZERO]
    } else {
        // The list keeps what it needs, up to half; the file goes below.
        let listed = listing(app, t, body.width, level).rows.len();
        let wanted = u16::try_from(listed).unwrap_or(u16::MAX);
        Layout::vertical([
            Constraint::Length(wanted.min(body.height / 2)),
            Constraint::Length(1),
            Constraint::Min(0),
        ])
        .areas(body)
    };
    [list, rule, inside(detail)]
}

/// The most rows of the selected file you can have read past in a Files
/// screen `area` large: its last row is then in sight.
pub(super) fn read_most(app: &App, area: Rect) -> usize {
    let tab = &app.files;
    let (Some(a), Some(Ok(text))) = (tab.current(), tab.text()) else {
        return 0;
    };
    // Where things are doesn't depend on their colours.
    let t = Theme::plain();
    let level = app.details.level(Screen::Files);
    let [list, _, detail] = panes(app, &t, area, level);
    let shown = listing(app, &t, list.width, level).shown(list.height);
    let head = head_rows(app, a, &t, detail, level, &shown).len();
    // One row says what's above.
    let room = usize::from(detail.height).saturating_sub(head + 1);
    let all = text_rows(app, a.path.as_deref(), text, &t, usize::from(detail.width)).len();
    if all <= room + 1 { 0 } else { all - room }
}

/// The list, in a pane `width` wide.
fn listing(app: &App, t: &Theme, width: u16, level: Level) -> Listing {
    let tab = &app.files;
    let across = width;
    let width = usize::from(width.saturating_sub(MARGIN * 2));
    let selected = tab.current().map(|a| a.id);
    let mut rows = Vec::new();
    let (mut picked, mut starts) = (0..0, Vec::new());
    let mut item = |rows: &mut Vec<Row>, a: &ArtifactInfo, name: &str| {
        let made = made(app, a, level);
        starts.push(rows.len());
        if Some(a.id) == selected {
            picked = rows.len()..rows.len() + 1;
            let row = line(name, &made, t.strong, t.muted, width);
            let row = row.marked(PICKED, t.accent).on(Listed::File(a.id));
            rows.push(row.fill(0, across, t.picked));
        } else {
            let row = line(name, &made, t.text, t.muted, width);
            rows.push(row.on(Listed::File(a.id)));
        }
    };
    let ordered = tab.ordered();
    if tab.folders {
        let mut folder = None;
        for a in &ordered {
            let (dir, name) = match a.path.as_deref() {
                Some(path) => path
                    .rsplit_once('/')
                    .map_or(("", path), |(dir, name)| (dir, name)),
                None => ("kept by Forge", a.title.as_str()),
            };
            if folder != Some(dir) {
                folder = Some(dir);
                if !rows.is_empty() {
                    rows.push(Row::blank());
                }
                let dir = tail_cut(&format!("{}/", clean(dir)), width);
                rows.push(Row::text(MARGIN, dir, t.strong));
            }
            item(&mut rows, a, name);
        }
    } else {
        // No Code group until Git is built: its tab is hidden till then.
        for collection in Collection::ALL {
            let mut mine = ordered
                .iter()
                .filter(|a| Collection::of(a) == collection)
                .peekable();
            // Nothing in it: no heading for it.
            if mine.peek().is_none() {
                continue;
            }
            if !rows.is_empty() {
                rows.push(Row::blank());
            }
            rows.push(Row::text(MARGIN, collection.name(), t.strong));
            for a in mine {
                item(&mut rows, a, &a.title);
            }
        }
    }
    Listing {
        rows,
        picked,
        starts,
        ..Listing::unpicked(Vec::new())
    }
}

/// One file in the list: its `name`, and `made`, who made it and when, at
/// the right edge.
fn line(name: &str, made: &str, style: Style, about: Style, width: usize) -> Row {
    let made = tail_cut(made, width / 2);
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

/// Who made a file and when, as far as Forge knows; with details, in which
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
    if parts.is_empty() && level == Level::Details && a.path.is_some() {
        return "not committed".into();
    }
    parts.join(" · ")
}

/// The selected file: its title, what it is, and its text from where you've
/// read to; with details, where it is too. What its line in the list has
/// `shown` isn't said again.
fn detail_rows(app: &App, t: &Theme, area: Rect, level: Level, shown: &Shown) -> Vec<Row> {
    let tab = &app.files;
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
        None => rows.push(Row::text(0, "Loading…", t.muted)),
        Some(Err(why)) => rows.extend(
            wrap(&clean(why), width)
                .into_iter()
                .map(|l| Row::text(0, l, t.muted)),
        ),
        Some(Ok(text)) => {
            let lines = text_rows(app, a.path.as_deref(), text, t, width);
            let room = height.saturating_sub(rows.len()).max(1);
            let page = wheel::page(room);
            let from = tab.scroll.min(lines.len().saturating_sub(1));
            let more = lines.len().saturating_sub(from + room);
            let take = if more > 0 { room - 1 } else { room };
            if from > 0 {
                let above = format!("… {from} lines above · pgup");
                rows.push(Row::text(0, above, t.muted).on(Target::More(-page)));
            }
            let take = take.saturating_sub(usize::from(from > 0));
            let more = lines.len().saturating_sub(from + take);
            rows.extend(lines.into_iter().skip(from).take(take));
            if more > 0 {
                let below = format!("… {more} more lines · pgdn");
                rows.push(Row::text(0, below, t.muted).on(Target::More(page)));
            }
        }
    }
    rows.truncate(height);
    rows
}

/// The text of the file at `path` in rows: what it marks up drawn as in the
/// chat, or as it is when it isn't Markdown. A project's file has its name
/// for a path.
pub(super) fn text_rows(
    app: &App,
    path: Option<&str>,
    text: &str,
    t: &Theme,
    width: usize,
) -> Vec<Row> {
    let text = clean(text);
    let marked = |path: &str| Path::new(path).extension().is_some_and(|e| e == "md");
    // What a run made and Forge keeps has no file: it's a bot's text.
    if !path.is_none_or(marked) {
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
    words.page()
}

/// What the selected file is, over its text: its title, then its kind where
/// the title doesn't name it, and who made it and when, unless its line in the
/// list has `shown` that whole; with details, where it is too.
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
    let kind = Some(kind_name(a.kind)).filter(|kind| !a.title.eq_ignore_ascii_case(kind));
    let made = Some(made(app, a, level)).filter(|made| !shown.says(made));
    let facts = kind.into_iter().chain(made.as_deref());
    let facts = facts.chain(a.pinned.then_some("pinned"));
    let facts = facts.collect::<Vec<_>>().join(" · ");
    let place = a.path.as_deref().filter(|_| level == Level::Details);
    let lines = [Some(facts), place.map(clean)];
    let lines = lines.into_iter().flatten().filter(|line| !line.is_empty());
    let lines: Vec<String> = lines.collect();
    let mut whole: Vec<String> = lines.iter().flat_map(|line| wrap(line, width)).collect();
    if rows.len() + whole.len() + 1 > most {
        whole = lines.iter().map(|line| tail_cut(line, width)).collect();
    }
    rows.extend(whole.into_iter().map(|line| Row::text(0, line, t.muted)));
    rows.push(Row::blank());
    rows.truncate(most);
    rows
}

#[cfg(test)]
mod tests {
    use super::super::tests::screen;
    use crate::tui::app::{Focus, Msg, Screen};
    use crate::tui::files::FilesMsg;
    use crate::tui::files::tests::knowledge;
    use crate::tui::keys::tests::{press, with_bots};
    use crate::tui::spots::Target;
    use ratatui::crossterm::event::KeyCode;

    fn on_files() -> crate::tui::app::App {
        let mut app = with_bots();
        app.show(Screen::Files, Focus::Navigating);
        app
    }

    /// A folder's name is a file's path, which a bot may have made: it's
    /// drawn without the letters of an escape, as the file's name is.
    #[test]
    fn a_folder_is_drawn_clean() {
        let mut app = on_files();
        let mut listed = knowledge();
        listed[0].path = Some("know\u{1b}[2Jledge/GLOSSARY.md".into());
        app.update(Msg::Files(FilesMsg::Listed(listed)));
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Char('t'));
        let shot = screen(&app, 80, 24);
        assert!(shot.lines().any(|row| row.trim() == "knowledge/"), "{shot}");
        assert!(!shot.contains("[2J"), "{shot}");
    }

    #[test]
    fn the_last_file_by_folder_hides_no_row_of_a_list_that_fits() {
        let mut app = on_files();
        app.update(Msg::Files(FilesMsg::Listed(knowledge())));
        press(&mut app, KeyCode::Down);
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
        // The last file is the list's last row: no file follows it.
        let next = rows[picked.expect("a selected file") + 1];
        assert!(next.starts_with('─'), "{next}:\n{shot}");
    }

    /// A group's name with nothing under it would take rows from the file
    /// below, and say nothing.
    #[test]
    fn a_group_with_no_files_isnt_named() {
        let mut app = on_files();
        let mut listed = knowledge();
        for file in &mut listed {
            file.pinned = true;
        }
        app.update(Msg::Files(FilesMsg::Listed(listed)));
        let shot = screen(&app, 80, 24);
        assert!(shot.lines().any(|row| row.trim() == "Pinned"), "{shot}");
        for group in ["Knowledge", "Made by runs", "Brought in"] {
            assert!(!shot.contains(group), "{group}:\n{shot}");
        }
        app.update(Msg::Files(FilesMsg::Listed(Vec::new())));
        let shot = screen(&app, 80, 24);
        assert!(shot.contains("its specs show here once it has"), "{shot}");
        assert!(!shot.contains("↑/↓ files"), "no key of a list: {shot}");
    }

    #[test]
    fn files_are_grouped_by_what_they_are_with_who_made_them() {
        let mut app = on_files();
        let shot = screen(&app, 164, 40);
        assert!(shot.contains("Loading the files…"), "{shot}");
        let mut listed = knowledge();
        listed[1].pinned = true;
        app.update(Msg::Files(FilesMsg::Listed(listed)));
        app.update(Msg::Files(FilesMsg::Shown {
            id: 2,
            text: Ok("# Use SQLite\n\nOne writer thread.".into()),
        }));
        let shot = screen(&app, 164, 40);
        for said in [
            "Pinned",
            "› Use SQLite",
            "Onur · dec 6",
            "Knowledge",
            "Glossary",
            "CSV export",
            "decision · pinned",
            "One writer thread.",
            "↓ files",
        ] {
            assert!(shot.contains(said), "{said}:\n{shot}");
        }
        let made = shot.matches("Onur · dec 6").count();
        assert_eq!(made, 3, "once for each file, picked or not: {shot}");
        assert!(!shot.contains("isn't in this version yet"), "{shot}");
        assert!(
            !shot.contains("Git screen"),
            "no Code group till Git: {shot}"
        );
        // A file's path and its run show with the details.
        for folded in ["run #12", "knowledge/adr/0001-sqlite.md"] {
            assert!(!shot.contains(folded), "{folded}:\n{shot}");
        }
        app.switch_details();
        let shot = screen(&app, 164, 40);
        for said in [
            "Onur · run #12 · dec 6",
            "decision · pinned",
            "knowledge/adr/0001-sqlite.md",
        ] {
            assert!(shot.contains(said), "{said}:\n{shot}");
        }
        app.switch_details();

        press(&mut app, KeyCode::Down);
        let shot = screen(&app, 164, 40);
        for said in ["↑/↓ files", "space unpin", "pgup/pgdn read", "t by folder"] {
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

    /// Who made a file and when, its line says, and its head where that's
    /// cut there.
    #[test]
    fn who_made_a_file_is_said_whole_once() {
        let mut app = on_files();
        let mut listed = knowledge();
        listed[0].by = Some("documentation-writer-of-shop".into());
        app.update(Msg::Files(FilesMsg::Listed(listed)));
        let whole = "documentation-writer-of-shop · dec 6";
        for (width, height) in [(110, 30), (164, 40), (80, 24)] {
            let shot = screen(&app, width, height);
            assert_eq!(shot.matches(whole).count(), 1, "{width}: {shot}");
        }
        // It wraps there, rather than being cut again.
        let mut listed = knowledge();
        listed[0].by = Some("documentation-writer-of-the-shop".into());
        app.update(Msg::Files(FilesMsg::Listed(listed)));
        let shot = screen(&app, 110, 30);
        let head = shot.lines().filter_map(|row| row.split_once('│'));
        let head: Vec<&str> = head.flat_map(|(_, row)| row.split_whitespace()).collect();
        let whole = "documentation-writer-of-the-shop · dec 6";
        assert!(head.join(" ").contains(whole), "{shot}");
    }

    /// However long a file's name and path are, a line of its text and what
    /// more there is of it stay in a small window, also further down.
    #[test]
    fn a_files_head_leaves_room_for_its_text() {
        let mut long = knowledge().remove(0);
        long.title = "how the shop keeps ".repeat(4);
        long.path = Some(format!(
            "knowledge/{}orders.md",
            "of-the-web-shop/".repeat(5)
        ));
        long.by = Some("documentation-writer".into());
        let files = (1..=15).map(|id| forge_proto::ArtifactInfo { id, ..long.clone() });
        let files: Vec<_> = files.collect();
        let text: Vec<String> = (1..=40).map(|n| format!("- line {n} of it")).collect();
        for (width, height) in [(60, 20), (66, 20), (80, 20), (80, 24)] {
            let mut app = on_files();
            app.switch_details();
            app.update(Msg::Resized { width, height });
            app.update(Msg::Files(FilesMsg::Listed(files.clone())));
            app.update(Msg::Files(FilesMsg::Shown {
                id: 1,
                text: Ok(text.join("\n")),
            }));
            let top = screen(&app, width, height);
            assert!(top.contains("• line 1 of it"), "{width}: {top}");
            assert!(top.contains("more lines · pgdn"), "{width}: {top}");
            // Where the path has a row, `…` says that it goes on.
            let path = top.lines().find(|row| row.starts_with("   knowledge/"));
            assert!(path.is_none_or(|row| row.ends_with('…')), "{width}: {top}");
            press(&mut app, KeyCode::PageDown);
            let down = screen(&app, width, height);
            for said in ["of it\n", "lines above · pgup", "more lines · pgdn"] {
                assert!(down.contains(said), "{said:?} at {width}: {down}");
            }
        }
    }

    /// Files out of view are counted under those in it, and only then.
    #[test]
    fn a_file_out_of_view_is_counted() {
        use crate::tui::mouse::tests::click_on;
        let mut app = on_files();
        app.update(Msg::Resized {
            width: 80,
            height: 24,
        });
        app.update(Msg::Files(FilesMsg::Listed(knowledge())));
        assert!(!screen(&app, 80, 24).contains(" more"));
        let one = knowledge().remove(1);
        let many = (10..50).map(|id| forge_proto::ArtifactInfo { id, ..one.clone() });
        app.update(Msg::Files(FilesMsg::Listed(many.collect())));
        for (width, height) in [(60, 20), (80, 24), (164, 40)] {
            let shot = screen(&app, width, height);
            assert!(shot.contains("↓ ") && shot.contains(" more"), "{shot}");
        }
        // A click on the count goes on to them, and back.
        let picked = |app: &crate::tui::app::App| app.files.current().map(|a| a.id);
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
    fn narrow_the_file_goes_under_the_list_and_reads_on() {
        let mut app = on_files();
        app.update(Msg::Files(FilesMsg::Listed(knowledge())));
        let long = (1..=60).fold(String::new(), |all, n| all + &format!("line {n}\n"));
        app.update(Msg::Files(FilesMsg::Shown {
            id: 1,
            text: Ok(long),
        }));
        press(&mut app, KeyCode::Down);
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
        assert!(shot.contains("10 lines above · pgup"), "{shot}");
        assert!(shot.contains("line 11"), "{shot}");
        assert!(!shot.contains("line 1\n"), "{shot}");
    }

    /// A file nobody committed yet shows its title and text; that it isn't
    /// committed, and where it is, show with the details.
    #[test]
    fn that_a_file_isnt_committed_shows_with_the_details() {
        let mut app = on_files();
        let mut listed = knowledge();
        listed[0].by = None;
        listed[0].at_ms = None;
        app.update(Msg::Files(FilesMsg::Listed(listed)));
        app.update(Msg::Files(FilesMsg::Shown {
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
    fn a_file_forged_wont_show_says_why() {
        let mut app = on_files();
        app.update(Msg::Files(FilesMsg::Listed(knowledge())));
        app.update(Msg::Files(FilesMsg::Shown {
            id: 1,
            text: Err("file 1 can't be shown: it isn't text".into()),
        }));
        let shot = screen(&app, 120, 30);
        assert!(
            shot.contains("file 1 can't be shown: it isn't text"),
            "{shot}"
        );
        app.update(Msg::Files(FilesMsg::Listed(Vec::new())));
        let shot = screen(&app, 120, 30);
        assert!(shot.contains("The factory's glossary, its"), "{shot}");
    }

    /// What a Markdown file marks up is drawn; any other file is as it is.
    #[test]
    fn a_markdown_file_is_drawn_and_another_is_as_written() {
        let mut app = on_files();
        app.update(Msg::Files(FilesMsg::Listed(knowledge())));
        let text = "# Orders\n\nAn **order** is `paid`.\n";
        app.update(Msg::Files(FilesMsg::Shown {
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
        app.update(Msg::Files(FilesMsg::Shown {
            id: 1,
            text: Ok("See #61.".into()),
        }));
        let shown = screen(&app, 164, 40);
        let y = shown.lines().position(|row| row.contains("See #61."));
        let at = (72, u16::try_from(y.expect("its text")).expect("a row"));
        assert_eq!(app.spots.at(at.into()), Some(Target::Link(61)), "{shown}");
        app.update(Msg::Files(FilesMsg::Shown {
            id: 1,
            text: Ok(text.into()),
        }));
        for a in app.files.list.iter_mut().flatten() {
            a.path = Some("knowledge/orders.toml".into());
        }
        let shown = screen(&app, 164, 40);
        assert!(shown.contains("# Orders"), "{shown}");
        assert!(shown.contains("An **order** is `paid`."), "{shown}");
    }
}
