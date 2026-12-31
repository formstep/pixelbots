//! A bot's memory (spec §5.3, §17.2, docs/design/memory.md): its memories by
//! project, one line each, those that went lately after them, and under the
//! list what the selected one's line has no room for: the rest of its text,
//! what its `!` means, why its bot believes it, its tags and when it was last
//! used. A memory's id `forge memory` says.

use super::avatar::Look;
use super::cursor::Cursor;
use super::links::{linked_in, note_links};
use super::panes::{Listing, Shown};
use super::rows::{Row, paint, paint_targets};
use super::text::{tail_cut, wrap, wrap_styled, wrap_under};
use super::words::Words;
use super::{MARGIN, Theme, airy, avatar, inside};
use crate::tui::app::App;
use crate::tui::memory::{Entry, Of};
use crate::tui::spots::{List, Listed, Pane};
use forge::columns::wide;
use forge::memories::{heading, learned, now, tags_and_use, went, went_when, whose};
use forge::text::{clean, one_line};
use forge_proto::MemoryInfo;
use forge_text::markup::brief;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Style;
use ratatui::text::Span;

/// The most rows the selected memory's text takes.
const TEXT_ROWS: usize = 12;
/// The rows the list keeps, however much there is to say under it: the
/// selected line, one beside it, and how many more there are.
const LIST_ROWS: usize = 3;
/// What a marked memory's `!` means.
const MARKED: &str = "! Saved after its run read untrusted content; a run that reads it counts as \
                      having read it too.";

pub(super) fn memory(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    let top = u16::from(airy(app, area));
    let page = Rect {
        y: area.y + top,
        height: area.height.saturating_sub(top),
        ..area
    };
    let width = usize::from(inside(page).width);
    app.spots.pane(area, Pane::List);
    if app.memory.list.is_none() {
        paint(frame, page, &unlisted(app, t, width));
        return;
    }
    let Some(lit) = app.memory_lit() else {
        let bot = clean(&app.memory.bot);
        let lines = wrap(&format!("{bot} saves what it learns as it works."), width);
        let lines = lines.into_iter();
        let rows: Vec<Row> = lines.map(|l| Row::text(MARGIN, l, t.muted)).collect();
        paint(frame, page, &rows);
        return;
    };
    let listing = listing(app, t, lit, page.width);
    let height = usize::from(page.height);
    let kept = listing.rows.len().min(LIST_ROWS);
    // A blank row stands between them.
    let room = height.saturating_sub(kept + 1);
    let mut under_it = detail(app, t, lit, &listing.shown(1), width, room);
    under_it.insert(0, Row::blank());
    let shown = height.saturating_sub(under_it.len()).max(1);
    let shown = u16::try_from(shown.min(listing.rows.len())).unwrap_or(u16::MAX);
    let [over, under] =
        Layout::vertical([Constraint::Length(shown), Constraint::Min(0)]).areas(page);
    listing.draw(frame, app, t, List::Memories, over);
    paint_targets(frame, &app.spots, under, &under_it);
    note_links(app, t, under, &under_it);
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

/// The groups of memories, `lit` picked, in a page `across` columns wide.
fn listing(app: &App, t: &Theme, lit: Entry<'_>, across: u16) -> Listing {
    let width = usize::from(across.saturating_sub(MARGIN * 2));
    let mut listing = Listing {
        spare: LIST_ROWS - 1,
        ..Listing::unpicked(Vec::new())
    };
    for group in app.memory_groups() {
        if !listing.rows.is_empty() {
            listing.rows.push(Row::blank());
        }
        let name = match group.of {
            Of::Kept(whose) => heading(whose),
            Of::Gone => "gone lately".into(),
        };
        let name = tail_cut(&name, width);
        listing.rows.push(Row::text(MARGIN, name, t.strong));
        for m in group.memories {
            let own = listing.rows.len()..listing.rows.len() + 1;
            let picked = m == lit;
            let row = line(t, m, picked, app.now_ms, width);
            listing.rows.push(if picked {
                listing.picked = own.clone();
                Cursor::on_page(app).row(t, row, across)
            } else {
                row
            });
            listing.lines.push(own);
        }
    }
    listing
}

/// One memory in the list, `width` columns wide: `!` if it's marked, its
/// first words, and at the right edge that it's yours, or how it went and
/// when.
fn line(t: &Theme, entry: Entry<'_>, picked: bool, now_ms: i64, width: usize) -> Row {
    let Entry { memory: m, gone } = entry;
    let right = match gone {
        Some(gone) => went_when(gone, now_ms),
        None if m.by_you => "yours".into(),
        None => String::new(),
    };
    let right = tail_cut(&right, width / 2);
    let flag = if m.tainted { "! " } else { "" };
    let beside = if right.is_empty() {
        0
    } else {
        wide(&right) + 2
    };
    let room = width.saturating_sub(wide(flag) + beside);
    let text = tail_cut(&preview(m), room);
    let gap = width.saturating_sub(wide(flag) + wide(&text) + wide(&right));
    let style = match (picked, gone) {
        (true, _) => t.strong,
        (false, Some(_)) => t.muted,
        (false, None) => t.text,
    };
    Row::new(
        MARGIN,
        vec![
            Span::styled(flag, t.accent),
            Span::styled(text, style),
            Span::raw(" ".repeat(gap)),
            Span::styled(right, t.muted),
        ],
    )
    .on(Listed::Memory(m.id))
}

fn preview(m: &MemoryInfo) -> String {
    brief(&clean(&m.text))
}

/// Why the bot believes a memory, and of one that went what stands in its
/// place, why it went and whose it was, a line each.
fn why(Entry { memory: m, gone }: Entry<'_>) -> Vec<String> {
    let Some(gone) = gone else {
        return Vec::from_iter(learned(m));
    };
    let from = [Some(whose(&m.whose)), learned(m)].into_iter().flatten();
    let from = from.collect::<Vec<_>>().join(" · ");
    now(gone).into_iter().chain([went(gone), from]).collect()
}

/// What stands under the list, `width` wide and in at most `room` rows: what
/// the selected memory's line hasn't `shown` whole of its text, what its `!`
/// means, why its bot believes it, and its tags and use.
fn detail(
    app: &App,
    t: &Theme,
    entry: Entry<'_>,
    shown: &Shown,
    width: usize,
    room: usize,
) -> Vec<Row> {
    let m = entry.memory;
    let mut about = Vec::new();
    if m.tainted {
        about.extend(said(app, t, (MARKED, t.accent), width));
    }
    for line in why(entry) {
        about.extend(said(app, t, (&line, t.muted), width));
    }
    // A gone one's line has no room for it.
    let yours = (m.by_you && entry.gone.is_some()).then(|| "yours".to_string());
    let facts = yours.into_iter().chain([tags_and_use(m, app.now_ms)]);
    let facts = facts.collect::<Vec<_>>().join(" · ");
    about.extend(said(app, t, (&facts, t.muted), width));
    // The text gives way to what stands under it, but for a row of its own.
    let limit = room.saturating_sub(about.len()).clamp(1, TEXT_ROWS);
    let mut rows = rest_of_text(t, m, shown, width, limit);
    rows.extend(about);
    rows.truncate(room);
    rows
}

/// A line of Forge's in rows `width` wide, the cards it names as links.
fn said(app: &App, t: &Theme, line: (&str, Style), width: usize) -> Vec<Row> {
    let spans = linked_in(app, line, t, usize::MAX);
    let parts: Vec<(&str, Style)> = spans.iter().map(|s| (&*s.content, s.style)).collect();
    let lines = wrap_styled(&parts, width).into_iter();
    lines
        .map(|line| Row::new(MARGIN, line.spans))
        .collect::<Vec<_>>()
}

/// The text of a memory in at most `limit` rows, unless its line has `shown`
/// all of it.
fn rest_of_text(t: &Theme, m: &MemoryInfo, shown: &Shown, width: usize, limit: usize) -> Vec<Row> {
    let text = clean(&m.text);
    let preview = preview(m);
    if text == preview && shown.says(&preview) {
        return Vec::new();
    }
    let words = Words {
        text: &text,
        links: Vec::new(),
        you: Vec::new(),
        t,
        width,
    };
    let mut rows = words.page();
    if rows.len() > limit {
        rows.truncate(limit);
        if let Some(last) = rows.last_mut() {
            ellipsis(last, width, t);
        }
    }
    let edge = " ".repeat(usize::from(MARGIN));
    let rows = rows.into_iter();
    rows.map(|row| row.after([Span::raw(edge.clone())]))
        .collect()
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
    use crate::tui::app::{Msg, Screen};
    use crate::tui::keys::tests::{press, with_bots};
    use crate::tui::memory::tests::{dropped, listed, listed_with, memory};
    use ratatui::crossterm::event::KeyCode;

    /// The rows under a list that shows nothing of `m`, `width` wide.
    fn under(t: &Theme, memory: &MemoryInfo, width: usize) -> Vec<Row> {
        let m = Entry { memory, gone: None };
        detail(&with_bots(), t, m, &Shown::default(), width, usize::MAX)
    }

    #[test]
    fn a_memorys_line_has_words_and_its_detail_reads_the_marks() {
        let text = "**Seed** [the database](https://example.com).\n\n- [x] checked\n\n```sh\ncargo test\n```\n~~do not ship~~";
        let m = memory(1, text);
        assert_eq!(preview(&m), "Seed the database. checked ~~do not ship~~");
        let t = Theme::color();
        let rows = under(&t, &m, 60);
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
        let rows = under(&t, &long, 20);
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
            let m = Entry {
                memory: &memory(1, source),
                gone: None,
            };
            let t = Theme::color();
            let listing = Listing {
                picked: 0..1,
                ..Listing::unpicked(vec![line(&t, m, true, 0, 94)])
            };
            let rows = detail(&with_bots(), &t, m, &listing.shown(1), 90, usize::MAX);
            let facts = rows.last().map(|row| row.line.to_string());
            assert_eq!(facts.as_deref(), Some("   db · never used yet"), "{source}");
            // Under the text stand why its bot believes it and its facts.
            assert_eq!(rows.len() > 2, repeated, "{source}");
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
        for (width, height, lines) in [(60, 20, 8), (80, 20, 8), (80, 24, 12)] {
            let mut tainted = memory(2, &["One line of it."].repeat(lines).join("\n"));
            tainted.tainted = true;
            tainted.tags = ["database", "migrations", "staging-proxy", "release"]
                .map(String::from)
                .to_vec();
            app.update(listed(vec![tainted]));
            let shot = screen(&app, width, height);
            for said in [
                "! Saved after its run read untrusted content",
                "learned in the factory's chat: the suite failed",
                "database, migrations, staging-proxy, release",
                // It wraps in the narrow one.
                "used yet",
            ] {
                assert!(shot.contains(said), "{said}, {width}×{height}: {shot}");
            }
        }
    }

    #[test]
    fn expanded_markdown_cannot_push_the_taint_explanation_offscreen() {
        for t in [Theme::color(), Theme::plain()] {
            let mut app = with_bots();
            app.open_memory("developer");
            app.update(Msg::Resized {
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
                "! Saved after its run read untrusted content; a run",
                "that reads it counts as having read it too.",
            ] {
                assert!(shot.contains(said), "{said}: {shot}");
            }
            assert!(shot.contains('…'), "the body is visibly truncated: {shot}");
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
        let empty = "\n   developer saves what it learns as it works.\n";
        assert!(shot.contains(empty), "{shot}");

        app.update(listed(vec![
            memory(1, "Seed the test database first.\nThe suite assumes it."),
            memory(2, "Port 8080 is the staging proxy."),
        ]));
        assert_eq!(app.screen, Screen::Memory);
        let shot = screen(&app, 100, 24);
        for said in [
            "developer    work  › memory",
            "\n   every project\n",
            "› ",
            "Seed the test database first.",
            "The suite assumes it.",
            "! Port 8080 is the staging proxy.",
            "↑/↓ memory",
            "\n   db · never used yet\n",
        ] {
            assert!(shot.contains(said), "{said}:\n{shot}");
        }
        assert!(!shot.contains("Saved after its run read"), "{shot}");
        // `forge memory` says the rest; the order needs no saying.
        for gone in ["memory 1", "newest first", "of at most 500"] {
            assert!(!shot.contains(gone), "{gone}:\n{shot}");
        }

        press(&mut app, KeyCode::Down);
        let shot = screen(&app, 100, 24);
        let said = "! Saved after its run read untrusted content";
        assert!(shot.contains(said), "{shot}");
        // Small, the list and the selected one still fit.
        let shot = screen(&app, 60, 16);
        assert!(shot.contains("! Saved after its run"), "{shot}");
    }

    /// The picked memory is lit across its pane with the mark in the margin,
    /// as every list's row is, and a click on the header's other view goes there.
    #[test]
    fn a_memory_is_picked_as_in_any_list_and_its_work_is_a_click_away() {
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

    #[test]
    fn what_you_wrote_says_so_once_at_the_right_or_under_a_gone_row() {
        let yours = |id| MemoryInfo {
            by_you: true,
            ..memory(id, "Seed the test database first.")
        };
        let mut app = with_bots();
        app.open_memory("developer");
        app.update(listed(vec![yours(1)]));
        let shot = screen(&app, 80, 24);
        let row = shot
            .lines()
            .find(|row| row.contains('›') && row.contains("Seed"));
        assert!(row.is_some_and(|row| row.ends_with("  yours")), "{shot}");
        assert_eq!(shot.matches("yours").count(), 1, "{shot}");

        app.update(listed_with(Vec::new(), vec![dropped(yours(1))]));
        let shot = screen(&app, 80, 24);
        assert!(
            shot.contains("\n   yours · db · never used yet\n"),
            "{shot}"
        );
        assert_eq!(shot.matches("yours").count(), 1, "{shot}");
    }

    #[test]
    fn the_lit_memory_says_when_it_was_last_used_as_seen_from_now() {
        const DAY: i64 = 24 * 60 * 60 * 1000;
        let mut app = with_bots();
        app.open_memory("developer");
        app.now_ms = crate::tui::project_files::tests::NOW;
        let mut used = memory(1, "Seed the test database first.");
        used.tags.push("staging".into());
        for (days, day) in [(0, ""), (1, "yesterday "), (4, "dec 22 ")] {
            let at = app.now_ms - days * DAY;
            used.last_used_at_ms = Some(at);
            app.update(listed(vec![used.clone()]));
            let shot = screen(&app, 80, 24);
            let clock = forge::when::clock(at);
            let said = format!("\n   db, staging · last used {day}{clock}\n");
            assert!(shot.contains(&said), "{said}{shot}");
        }
    }

    /// Memories out of view are counted, however few rows the list has left;
    /// a list that shows them all isn't.
    #[test]
    fn a_memory_out_of_view_is_never_unsaid() {
        let mut app = with_bots();
        app.update(Msg::Resized {
            width: 80,
            height: 24,
        });
        app.open_memory("developer");
        let mut many: Vec<MemoryInfo> = (1..=40)
            .map(|id| memory(id, &format!("Note number {id}.")))
            .collect();
        app.update(listed(many[..2].to_vec()));
        let few = screen(&app, 80, 24);
        assert!(!few.contains(" more"), "{few}");
        app.update(listed(many.clone()));
        let long = screen(&app, 80, 24);
        assert!(long.contains("↓ ") && long.contains(" more"), "{long}");
        // A click on the count goes on to them.
        let first = app.memory_lit().map(|m| m.memory.id);
        crate::tui::mouse::tests::click_on(&mut app, " more");
        assert!(app.memory_lit().map(|m| m.memory.id) > first);
        for _ in 0..40 {
            press(&mut app, KeyCode::Up);
        }
        assert_eq!(app.memory_lit().map(|m| m.memory.id), first);
        many[0].text = ["A line of it."; 40].join("\n");
        app.update(listed(many));
        for (width, height) in [(60, 20), (80, 24)] {
            let cut = screen(&app, width, height);
            assert!(cut.contains("↓ ") && cut.contains(" more"), "{cut}");
            assert!(cut.contains("› A line of it."), "{cut}");
        }
    }
}
