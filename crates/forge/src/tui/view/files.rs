//! The Files screen (spec §10.2, mockup `Files`): the files grouped by what
//! they are, each with who made it and when, or by folder; and the
//! selected one beside them, or under them where the terminal is narrow.
//! A file's path, its run and that it isn't committed yet show with the
//! Files screen's details (spec §17.1).

use super::chrome::{Grip, edge, hrule};
use super::links::note_links;
use super::rows::{Row, paint, paint_targets};
use super::text::{day, day_label, tail_cut, wrap, wrap_whole};
use super::words::Words;
use super::{BESIDE, MARGIN, PICKED, Theme, inside, list_and_detail};
use crate::tui::app::{App, Screen};
use crate::tui::details::Level;
use crate::tui::files::{Collection, FilesTab, kind_name};
use crate::tui::spots::{List, Listed, Pane, Target};
use crate::tui::wheel;
use forge::columns::wide;
use forge::text::clean;
use forge_proto::{ArtifactInfo, ArtifactKind};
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

pub(super) fn files(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    let tab = &app.files;
    let level = app.details.level(Screen::Files);
    let beside = area.width >= BESIDE;
    let [list, rule, detail] = panes(app, t, area, level);
    let [_, head, _] = parts(app, area);
    let head = Rect {
        width: list.width,
        ..head
    };
    paint(frame, inside(head), &[heading(tab, t, head.width)]);
    if tab.list.is_none() {
        let loading = Row::text(0, "Loading the files…", t.muted);
        paint(frame, inside(list), &[loading]);
    } else {
        paint_targets(frame, &app.spots, list, &shown_rows(app, t, list, level));
        let read = detail_rows(app, t, detail, level);
        paint_targets(frame, &app.spots, detail, &read);
        note_links(app, t, detail, &read);
        app.spots.pane(list, Pane::List);
        app.spots.pane(detail, Pane::Text);
    }
    if beside {
        edge(frame, t, rule, Grip::Free);
    } else if tab.list.is_some() {
        hrule(frame, t, rule);
    }
}

/// The list, what stands beside or under it, and the selected file, in
/// the screen's `area`. Beside the list, the file starts at the top, where
/// the screen's name is.
fn panes(app: &App, t: &Theme, area: Rect, level: Level) -> [Rect; 3] {
    let tab = &app.files;
    let [pad, _, body] = parts(app, area);
    let [list, rule, detail] = if area.width >= BESIDE {
        list_and_detail(area, body, pad.height, LIST)
    } else if tab.list.is_none() {
        [body, Rect::ZERO, Rect::ZERO]
    } else {
        // The list keeps what it needs, up to half; the file goes below.
        let listed = list_rows(tab, t, body.width, level).0.len();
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
    let [_, _, detail] = panes(app, &t, area, level);
    let head = head_rows(a, &t, usize::from(detail.width), level).len();
    // One row says what's above.
    let room = usize::from(detail.height).saturating_sub(head + 1);
    let all = text_rows(app, a, text, &t, usize::from(detail.width)).len();
    if all <= room + 1 { 0 } else { all - room }
}

/// The blank row on top, the screen's name and the rest.
fn parts(app: &App, area: Rect) -> [Rect; 3] {
    let pad = u16::from(super::roomy(app, area));
    Layout::vertical([
        Constraint::Length(pad),
        Constraint::Length(2),
        Constraint::Min(0),
    ])
    .areas(area)
}

/// The screen's name, how many files there are, and that they're by folder:
/// the names of the groups say it when they're by what they are.
fn heading(tab: &FilesTab, t: &Theme, width: u16) -> Row {
    let count = tab.files().len();
    let about = match &tab.list {
        Some(_) if tab.folders => format!(" · {count} · by folder"),
        Some(_) => format!(" · {count}"),
        None => String::new(),
    };
    let room = usize::from(width.saturating_sub(MARGIN * 2)).saturating_sub("Files".len());
    Row::new(
        0,
        vec![
            Span::styled("Files", t.strong),
            Span::styled(tail_cut(&about, room), t.muted),
        ],
    )
}

/// The list's rows that fit `area`, keeping the selected file in sight.
fn shown_rows(app: &App, t: &Theme, area: Rect, level: Level) -> Vec<Row> {
    let tab = &app.files;
    let (rows, at) = list_rows(tab, t, area.width, level);
    let height = usize::from(area.height);
    let start = at.map_or(0, |at| {
        // With the row under it and, for the first in a group, the
        // group's name.
        let below = (at + 2).min(rows.len());
        let keep = at.saturating_sub(usize::from(height > 2))..below;
        app.spots.top(List::Files, keep, rows.len(), height)
    });
    rows.into_iter().skip(start).take(height).collect()
}

/// The list's rows, and which one is the selected file's.
fn list_rows(tab: &FilesTab, t: &Theme, width: u16, level: Level) -> (Vec<Row>, Option<usize>) {
    let across = width;
    let width = usize::from(width.saturating_sub(MARGIN * 2));
    let selected = tab.current().map(|a| a.id);
    let mut rows = Vec::new();
    let mut at = None;
    let mut item = |rows: &mut Vec<Row>, a: &ArtifactInfo, name: &str| {
        let made = made(a, Said::Short, level);
        if Some(a.id) == selected {
            at = Some(rows.len());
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
        for a in ordered {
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
        return (rows, at);
    }
    for collection in Collection::ALL {
        let mine: Vec<&ArtifactInfo> = ordered
            .iter()
            .copied()
            .filter(|a| Collection::of(a) == collection)
            .collect();
        // Nothing in it: no heading for it.
        if mine.is_empty() {
            continue;
        }
        if !rows.is_empty() {
            rows.push(Row::blank());
        }
        rows.push(collection_row(t, collection, &mine, width));
        for a in mine {
            item(&mut rows, a, &a.title);
        }
    }
    // No Code group until Git is built: its tab is hidden till then.
    (rows, at)
}

/// A collection's heading: its name, and how many of each kind it holds.
fn collection_row(t: &Theme, c: Collection, mine: &[&ArtifactInfo], width: usize) -> Row {
    let mut kinds: Vec<String> = Vec::new();
    for kind in ArtifactKind::ALL {
        let n = mine.iter().filter(|a| a.kind == *kind).count();
        if n > 0 {
            let (one, many) = kind_name(*kind);
            kinds.push(format!("{n} {}", if n == 1 { one } else { many }));
        }
    }
    let about = format!("  {}", kinds.join(" · "));
    let name = c.name();
    Row::new(
        MARGIN,
        vec![
            Span::styled(name, t.strong),
            Span::styled(tail_cut(&about, width.saturating_sub(wide(name))), t.muted),
        ],
    )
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

/// How [`made`] says it: in a few words for the list, or in a sentence.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Said {
    Short,
    Long,
}

/// Who made a file and when, as far as Forge knows; with details, in which
/// run too, or that its file isn't committed yet.
fn made(a: &ArtifactInfo, said: Said, level: Level) -> String {
    let when = a.at_ms.and_then(day).and_then(|d| {
        let today = day(jiff::Timestamp::now().as_millisecond())?;
        Some(day_label(d, today))
    });
    let mut parts = Vec::new();
    if let Some(by) = &a.by {
        parts.push(match said {
            Said::Long => format!("by {}", clean(by)),
            Said::Short => clean(by),
        });
    }
    if let Some(run) = a.run.filter(|_| level == Level::Details) {
        parts.push(format!("run #{run}"));
    }
    if let Some(when) = when {
        parts.push(when);
    }
    if parts.is_empty() && level == Level::Details {
        return match (&a.path, said) {
            (Some(_), Said::Long) => "not committed yet: who made it isn't known".into(),
            (Some(_), Said::Short) => "not committed".into(),
            (None, _) => String::new(),
        };
    }
    parts.join(" · ")
}

/// The selected file: its title, what it is, who made it, and its text
/// from where you've read to; with details, where it is too.
fn detail_rows(app: &App, t: &Theme, area: Rect, level: Level) -> Vec<Row> {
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
    let mut rows = head_rows(a, t, width, level);
    match tab.text() {
        None => rows.push(Row::text(0, "Loading…", t.muted)),
        Some(Err(why)) => rows.extend(
            wrap(&clean(why), width)
                .into_iter()
                .map(|l| Row::text(0, l, t.muted)),
        ),
        Some(Ok(text)) => {
            let lines = text_rows(app, a, text, t, width);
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

/// A file's text in rows: what it marks up drawn as in the chat, or as it
/// is when it isn't Markdown.
fn text_rows(app: &App, a: &ArtifactInfo, text: &str, t: &Theme, width: usize) -> Vec<Row> {
    let text = clean(text);
    let marked = |path: &str| Path::new(path).extension().is_some_and(|e| e == "md");
    // What a run made and Forge keeps has no file: it's a bot's text.
    if !a.path.as_deref().is_none_or(marked) {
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

/// What the selected file is, over its text: its title, then its kind and
/// who made it; with details, where it is too.
fn head_rows(a: &ArtifactInfo, t: &Theme, width: usize, level: Level) -> Vec<Row> {
    let mut rows: Vec<Row> = wrap(&clean(&a.title), width)
        .into_iter()
        .map(|l| Row::text(0, l, t.strong))
        .collect();
    let mut facts = vec![kind_name(a.kind).0.to_string()];
    facts.extend(Some(made(a, Said::Long, level)).filter(|made| !made.is_empty()));
    facts.extend(a.pinned.then(|| "pinned".to_string()));
    let place = a.path.as_deref().filter(|_| level == Level::Details);
    let lines = [Some(facts.join(" · ")), place.map(clean)];
    let lines = lines.into_iter().flatten();
    rows.extend(lines.map(|line| Row::text(0, tail_cut(&line, width), t.muted)));
    rows.push(Row::blank());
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
        assert!(shot.contains("Pinned  1 glossary · 1 decision"), "{shot}");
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
            "Files · 3 ",
            "Pinned  1 decision",
            "› Use SQLite",
            "Onur · dec 6",
            "Knowledge  1 glossary · 1 spec",
            "Glossary",
            "CSV export",
            "decision · by Onur · dec 6 · pinned",
            "One writer thread.",
            "↓ files",
        ] {
            assert!(shot.contains(said), "{said}:\n{shot}");
        }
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
            "decision · by Onur · run #12 · dec 6 · pinned",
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
            "Files · 3 · by folder",
            "knowledge/",
            "knowledge/adr/",
            "0001-sqlite.md",
            "t by what",
        ] {
            assert!(shot.contains(said), "{said}:\n{shot}");
        }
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
        for said in ["› Glossary", "glossary", "CSV: comma-separated values."] {
            assert!(shot.contains(said), "{said}:\n{shot}");
        }
        for folded in ["not committed", "knowledge/GLOSSARY.md"] {
            assert!(!shot.contains(folded), "{folded}:\n{shot}");
        }
        app.switch_details();
        let shot = screen(&app, 164, 40);
        for said in [
            "not committed",
            "knowledge/GLOSSARY.md",
            "glossary · not committed yet: who made it isn't known",
        ] {
            assert!(shot.contains(said), "{said}:\n{shot}");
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
        app.update(Msg::Board(crate::tui::board::BoardMsg::Loaded(
            crate::tui::board::tests::board(),
        )));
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
