//! A bot's memory (spec §5.3, §17.2): its memories, one line each, and what
//! the selected one's line has no room for under them. `!` marks a memory saved after its
//! run read untrusted content. A memory's id, run, tags and use show with the
//! Memory screen's details (spec §17.1); its text and `!` always do.

use super::avatar::Look;
use super::cursor::Cursor;
use super::panes::{Listing, Shown};
use super::rows::{Row, paint, paint_targets};
use super::text::{tail_cut, wrap, wrap_under};
use super::words::Words;
use super::{MARGIN, Theme, airy, avatar, inside};
use crate::tui::app::App;
use crate::tui::details::Level;
use crate::tui::spots::{List, Listed, Pane};
use forge::columns::wide;
use forge::text::{clean, one_line};
use forge::when::clock;
use forge_proto::MemoryInfo;
use forge_text::markup::brief;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::Span;

/// The most rows the selected memory's text takes.
const TEXT_ROWS: usize = 12;

pub(super) fn memory(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    let top = u16::from(airy(app, area));
    let page = Rect {
        y: area.y + top,
        height: area.height.saturating_sub(top),
        ..area
    };
    let width = usize::from(inside(page).width);
    app.spots.pane(area, Pane::List);
    let tab = &app.memory;
    let mut rows = Vec::new();
    let Some(list) = &tab.list else {
        rows.extend(unlisted(app, t, width));
        paint(frame, page, &rows);
        return;
    };
    let Some(selected) = tab.current() else {
        let bot = clean(&tab.bot);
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
    let level = app.details;
    let all = &list.memories;
    let at = all.iter().position(|m| m.id == selected.id).unwrap_or(0);
    let lines = all.iter();
    let lines = lines.map(|m| {
        let picked = m.id == selected.id;
        let row = line(t, m, picked, page.width, level);
        if picked {
            Cursor::on_page(app).row(t, row, page.width)
        } else {
            row
        }
    });
    let listing = Listing {
        rows: lines.collect(),
        picked: at..at + 1,
        lines: (0..all.len()).map(|at| at..at + 1).collect(),
        ..Listing::unpicked(Vec::new())
    };
    // Two rows stand over the list. Keep its picked line and the blank
    // before the detail; the body must leave room for the taint explanation.
    let height = usize::from(page.height).saturating_sub(rows.len() + 2);
    let mut full = detail(
        t,
        selected,
        width,
        level,
        &listing.shown(1),
        height.saturating_sub(2),
    );
    if !full.is_empty() {
        full.insert(0, Row::blank());
    }
    let shown = height.saturating_sub(full.len()).max(1).min(all.len());
    // How many there are, the list says, unless too few of its rows show to
    // count the others.
    let count = match level {
        Level::Details => Some(format!("{} of at most {} memories", list.count, list.max)),
        Level::Overview if shown < all.len() && !listing.counts(shown) => {
            Some(format!("{} memories", list.count))
        }
        Level::Overview => None,
    };
    let about = count.into_iter().chain([order.into()]);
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

/// What stands for the memories while there are none to show: that they load,
/// beside their bot's face, or why they can't be read.
fn unlisted(app: &App, t: &Theme, width: usize) -> Vec<Row> {
    let Some(why) = &app.memory.failed else {
        let face = avatar::small(app, t, &app.memory.bot, Look::Around);
        let says = Span::styled(" loading…", t.muted);
        return vec![Row::new(MARGIN, vec![face, says])];
    };
    let says = format!("can't be read: {}", one_line(why));
    let lines = wrap_under("× ", &says, width).into_iter();
    lines.map(|line| Row::text(MARGIN, line, t.bad)).collect()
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
    let text = tail_cut(&preview(m), room);
    let gap = width.saturating_sub(wide(flag) + wide(&text) + wide(&source));
    Row::new(
        MARGIN,
        vec![
            Span::styled(flag, t.accent),
            Span::styled(text, if picked { t.strong } else { t.text }),
            Span::raw(" ".repeat(gap)),
            Span::styled(source, t.muted),
        ],
    )
    .on(Listed::Memory(m.id))
}

fn preview(m: &MemoryInfo) -> String {
    brief(&clean(&m.text))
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
fn detail(
    t: &Theme,
    m: &MemoryInfo,
    width: usize,
    level: Level,
    shown: &Shown,
    room: usize,
) -> Vec<Row> {
    let warning: Vec<_> = if m.tainted {
        wrap(
            "! Saved after its run read untrusted content; a run given it counts as having \
             read it too.",
            width,
        )
        .into_iter()
        .map(|line| Row::text(MARGIN, line, t.accent))
        .collect()
    } else {
        Vec::new()
    };
    let limit = TEXT_ROWS.min(room.saturating_sub(warning.len()));
    let mut rows: Vec<Row> = Vec::new();
    let text = clean(&m.text);
    let preview = preview(m);
    if text != preview || !shown.says(&preview) {
        let words = Words {
            text: &text,
            links: Vec::new(),
            you: Vec::new(),
            t,
            width,
        };
        let mut text = words.page();
        if text.len() > limit {
            text.truncate(limit);
            if let Some(last) = text.last_mut() {
                ellipsis(last, width, t);
            }
        }
        rows.extend(
            text.into_iter()
                .map(|row| row.after([Span::raw(" ".repeat(usize::from(MARGIN)))])),
        );
    }
    // Before what's only good to know: a small window cuts from the end.
    rows.extend(warning);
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

/// End a cut detail with an ellipsis, keeping the retained words' styles.
fn ellipsis(row: &mut Row, width: usize, t: &Theme) {
    let mut room = width.saturating_sub(1);
    let spans = std::mem::take(&mut row.line.spans);
    for mut span in spans {
        let mut kept = String::new();
        for (piece, wide) in forge::columns::drawn(&span.content) {
            if wide > room {
                break;
            }
            kept.push_str(piece);
            room -= wide;
        }
        let cut = kept.len() < span.content.len();
        span.content = kept.into();
        row.line.spans.push(span);
        if cut || room == 0 {
            break;
        }
    }
    row.line.push_span(Span::styled("…", t.muted));
}

#[cfg(test)]
mod tests {
    use super::super::tests::{buffer, screen};
    use super::*;
    use crate::tui::app::Screen;
    use crate::tui::keys::tests::{press, with_bots};
    use crate::tui::memory::tests::{listed, memory};
    use ratatui::crossterm::event::KeyCode;

    #[test]
    fn a_memorys_line_has_words_and_its_detail_reads_the_marks() {
        let text = "**Seed** [the database](https://example.com).\n\n- [x] checked\n\n```sh\ncargo test\n```\n~~do not ship~~";
        let m = memory(1, text);
        assert_eq!(preview(&m), "Seed the database. checked ~~do not ship~~");
        let t = Theme::color();
        let rows = detail(&t, &m, 60, Level::Overview, &Shown::default(), usize::MAX);
        let said = rows
            .iter()
            .map(|row| row.line.to_string())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            said.contains("• [x] checked") && said.contains("cargo test"),
            "{said}"
        );
        assert!(!said.contains("**") && !said.contains("```"), "{said}");
        let seed = rows
            .iter()
            .flat_map(|row| &row.line.spans)
            .find(|s| s.content == "Seed")
            .unwrap();
        assert_eq!(seed.style, t.strong);
        assert_eq!(m.text, text, "the memory that bots receive is unchanged");
        let long = memory(1, &format!("**{}end**", "long words ".repeat(300)));
        let rows = detail(
            &t,
            &long,
            20,
            Level::Overview,
            &Shown::default(),
            usize::MAX,
        );
        let words = &rows[..TEXT_ROWS];
        assert!(words.last().unwrap().line.to_string().ends_with('…'));
        assert!(
            words
                .iter()
                .all(|row| row.line.width() <= 20 + usize::from(MARGIN))
        );
        assert!(
            words[TEXT_ROWS - 1]
                .line
                .spans
                .iter()
                .any(|s| s.style == t.strong)
        );
    }

    #[test]
    fn a_whole_preview_omits_only_an_unchanged_single_line_memory() {
        for (source, repeated) in [
            ("Seed the database.", false),
            ("https://example.com", false),
            ("[guide](https://example.com)", true),
            ("**Seed** the database.", true),
        ] {
            let m = memory(1, source);
            let t = Theme::color();
            let listing = Listing {
                picked: 0..1,
                ..Listing::unpicked(vec![line(&t, &m, true, 100, Level::Overview)])
            };
            let rows = detail(&t, &m, 90, Level::Overview, &listing.shown(1), usize::MAX);
            assert_eq!(!rows.is_empty(), repeated, "{source}");
            if source.starts_with("[guide]") {
                assert!(
                    rows.iter()
                        .any(|r| r.line.to_string().contains("guide (https://example.com)"))
                );
            }
        }
    }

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
    fn expanded_markdown_cannot_push_the_taint_explanation_offscreen() {
        for t in [Theme::color(), Theme::plain()] {
            for details in [Level::Overview, Level::Details] {
                let mut app = with_bots();
                app.open_memory("developer");
                app.details = details;
                app.update(crate::tui::app::Msg::Resized {
                    width: 60,
                    height: 20,
                });
                let mut tainted = memory(2, "# One\n# Two\n# Three\n# Four\n# Five");
                tainted.tainted = true;
                app.update(listed(vec![tainted]));
                let shown = buffer(&app, &t, 60, 20);
                let shot = shown
                    .content()
                    .chunks(60)
                    .map(|row| {
                        row.iter()
                            .map(ratatui::buffer::Cell::symbol)
                            .collect::<String>()
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                for said in [
                    "! Saved after its run read untrusted content",
                    "a run",
                    "given it counts as having read it too.",
                ] {
                    assert!(shot.contains(said), "{details:?}: {shot}");
                }
                assert!(shot.contains('…'), "the body is visibly truncated: {shot}");
            }
        }
    }

    #[test]
    fn a_bots_memory_lists_its_notes_and_shows_the_selected_one_in_full() {
        let mut app = with_bots();
        app.open_memory("developer");
        let shot = screen(&app, 100, 24);
        assert!(shot.contains("\n   ▚▄▞ loading…\n"), "{shot}");
        app.memory.failed = Some("the database is locked".into());
        let shot = screen(&app, 100, 24);
        let why = "\n   × can't be read: the database is locked\n";
        assert!(shot.contains(why) && !shot.contains("loading"), "{shot}");
        app.update(listed(Vec::new()));
        let shot = screen(&app, 100, 24);
        assert!(shot.contains("developer saves what it learns"), "{shot}");

        app.update(listed(vec![
            memory(1, "Seed the test database first.\nThe suite assumes it."),
            memory(2, "Port 8080 is the staging proxy."),
        ]));
        assert_eq!(app.screen, Screen::Memory);
        // Whose it is stands over the list once, however wide the screen.
        for width in [164, 100, 62] {
            let shot = screen(&app, width, 24);
            let over = shot.lines().find(|row| row.ends_with("newest first"));
            let over = over.expect("the order they stand in");
            assert!(!over.contains("developer · "), "{width}: {shot}");
            assert!(shot.contains("developer"), "{width}: {shot}");
        }
        let shot = screen(&app, 100, 24);
        for said in [
            "developer    work  › memory",
            "newest first",
            "› ",
            "Seed the test database first.",
            "The suite assumes it.",
            "! Port 8080 is the staging proxy.",
            "↑/↓ memory",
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
        assert!(!app.details.shown());
        // Small, the list and the selected one still fit.
        let shot = screen(&app, 60, 16);
        assert!(shot.contains("! Saved after its run"), "{shot}");
    }

    /// The picked memory is lit across its pane with the mark in the margin,
    /// as every list's row is, and a click on the header's other view goes there.
    #[test]
    fn a_memory_is_picked_as_in_any_list_and_its_work_is_a_click_away() {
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
        let row = |y: u16| (0..100).map(move |x| (x, y));
        let picked = (0..24).find(|y| Some(shown[(0, *y)].bg) == t.picked.bg);
        let picked = picked.expect("a picked memory");
        let lit: Vec<u16> = row(picked)
            .filter(|at| Some(shown[*at].bg) == t.picked.bg)
            .map(|(x, _)| x)
            .collect();
        assert_eq!((lit[0], lit.last()), (0, Some(&99)), "edge to edge");
        assert_eq!(shown[(1, picked)].symbol(), "›");
        assert_eq!(shown[(3, picked)].symbol(), "S", "on the text's edge");

        click_on(&mut app, "work  › memory");
        assert_eq!(app.screen, Screen::Work);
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
        assert!(cut.contains("\n   40 memories · newest first\n"), "{cut}");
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
