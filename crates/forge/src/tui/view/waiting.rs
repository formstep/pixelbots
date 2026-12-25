//! Waiting (spec §10.4, §17.2; mockup `Waiting`): the sidebar, then
//! everything waiting on you, grouped by kind and oldest first in each
//! group, with the selected item in full under the list: an ask's card with
//! its answers, a mention's under the message it's about and a finished
//! card's under what its bot said last, an interrupted run
//! and what resuming does, or a run whose Claude Code doesn't start and where
//! to look.

mod quoted;

use super::ask::{Room, WIDEST, card};
use super::chat::panes;
use super::links::note_links;
use super::rows::{Row, paint, paint_targets};
use super::sidebar::sidebar;
use super::text::{cell, clock, left_out, tail_cut, wrap};
use super::{Theme, inside};
use crate::tui::app::App;
use crate::tui::not_done::whether_done;
use crate::tui::spots::{List, Listed, Pane};
use crate::tui::waiting::{Group, Item};
use forge::columns::wide;
use forge::text::{at_place, clean, one_line, place};
use quoted::{Quoted, under_its_message};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::Span;
use std::ops::Range;

/// Blank columns before the page's text, an ask's too, and after it: the
/// selected item is lit and an ask's card starts at the first of them.
const PAD: u16 = 2;
/// The column of an item's mark, on the edge of text: its words follow.
const MARK: usize = 2;
/// The column of an item's kind: the longest and the space after it.
const KIND: usize = 13;
/// The fewest rows of a cut list that spare one to count the rest.
const COUNTED: usize = 3;

pub(super) fn waiting(frame: &mut Frame<'_>, app: &App, t: &Theme, area: Rect) {
    let [side, rule, main] = panes(app, area);
    if side.width > 0 {
        sidebar(frame, app, t, [side, rule]);
    }
    // The list is as wide as the card under it.
    let inner = inside(main);
    let inner = Rect {
        width: inner.width.min(WIDEST),
        ..inner
    };
    let room = if main.height >= super::ROOMY {
        Room::Roomy
    } else {
        Room::Tight
    };
    let items = app.waiting_items();
    let mut rows = vec![Row::blank(); usize::from(room == Room::Roomy)];
    if items.is_empty() {
        rows.extend(said("Nothing waits on you.", t.strong, inner.width));
        rows.extend(said(
            "Asks, bots' requests for work and interrupted runs come here as they arise.",
            t.muted,
            inner.width,
        ));
        paint(frame, inner, &rows);
        return;
    }
    let selected = app.waiting_selected();
    let at = items
        .iter()
        .position(|(_, i)| Some(*i) == selected)
        .unwrap_or(0);
    // The selected item gets all but a row of the list and the gap above.
    let most = usize::from(inner.height).saturating_sub(rows.len() + 2);
    let full = detail(app, t, selected, inner.width, room, most);
    // The selected item comes first: its answers are what its keys do.
    // The list gets what's left, around the selected row.
    let height = usize::from(inner.height);
    let left = height.saturating_sub(rows.len() + 1 + full.len()).max(1);
    let counted = items.len() > left && left >= COUNTED;
    let shown = items.len().min(left - usize::from(counted));
    let from = app.spots.top(List::Waiting, at..at + 1, items.len(), shown);
    let top = rows.len();
    let mut above = None;
    for (group, item) in &items[from..from + shown] {
        // The first of a kind names it for those below.
        let kind = if above == Some(group) {
            ""
        } else {
            group.name()
        };
        above = Some(group);
        let picked = selected == Some(*item);
        rows.push(line(app, t, kind, *item, picked, inner.width));
    }
    if counted {
        rows.push(rest(&items, from..from + shown, t));
    }
    let list = Rect {
        y: inner.y + u16::try_from(top).unwrap_or(u16::MAX),
        height: u16::try_from(rows.len() - top).unwrap_or(u16::MAX),
        ..inner
    };
    app.spots.pane(list.intersection(inner), Pane::List);
    // A list too short to spare a row for the count has the gap's.
    let uncounted = shown < items.len() && !counted;
    rows.push(if uncounted {
        rest(&items, from..from + shown, t)
    } else {
        Row::blank()
    });
    rows.extend(full);
    rows.truncate(height);
    paint_targets(frame, &app.spots, inner, &rows);
    note_links(app, t, inner, &rows);
}

/// A sentence of Forge's on the edge of text, wrapped in `width` columns.
fn said(text: &str, style: Style, width: u16) -> Vec<Row> {
    wrap(text, usize::from(width.saturating_sub(PAD * 2)).max(10))
        .into_iter()
        .map(|line| Row::text(PAD, line, style))
        .collect()
}

/// How many items are above and below the ones `shown`; a click goes on to
/// the next one down, or up from the end.
fn rest(items: &[(Group, Item)], shown: Range<usize>, t: &Theme) -> Row {
    let counts = left_out(shown.start, items.len() - shown.end);
    let indent = PAD + u16::try_from(MARK).unwrap_or(0);
    let next = items
        .get(shown.end)
        .unwrap_or(&items[shown.start.saturating_sub(1)]);
    Row::text(indent, counts, t.muted).on(Listed::Item(next.1))
}

/// One item of the list: its `kind`, unless the one above says it, what it
/// is, and who, where and when at the right edge; marked and lit across if
/// it's selected.
fn line(app: &App, t: &Theme, kind: &str, item: Item, picked: bool, width: u16) -> Row {
    let (what, source) = match item {
        Item::Ask(id) => app.asks.get(id).map_or_else(
            || (String::new(), Vec::new()),
            |a| {
                let what = if app.asks.answering(id) {
                    "answering…".to_string()
                } else if let Some(done) = whether_done(a) {
                    // Its kind asks the rest.
                    format!("#{} {}", done.card, one_line(&done.title))
                } else {
                    forge::asks::what(a, &app.leads_chat())
                };
                let mut source = vec![clean(&a.requested_by)];
                let channel = a.channel.as_deref();
                source.extend(channel.map(|channel| place(channel, &app.leads_chat())));
                source.push(clock(a.created_at_ms));
                (what, source)
            },
        ),
        Item::Starting(n) => of_run(app, n, "waits for Claude Code to start"),
        Item::Run(n) => of_run(app, n, "was interrupted"),
    };
    let across = width;
    let width = usize::from(width);
    let room = width.saturating_sub(usize::from(PAD * 2) + MARK + KIND);
    // What it is goes before when, where and who, which the card says
    // again: as many of them go as it takes to say it whole. One that's too
    // long for the row alone still says who.
    let kept = |n: usize| source[..n].join(" · ");
    let least = usize::from(wide(&what) > room);
    let fits = |n: &usize| {
        let source = wide(&kept(*n));
        source <= room / 3 && (*n == least || wide(&what) + 2 + source <= room)
    };
    let n = (least..=source.len()).rev().find(fits).unwrap_or(least);
    let source = tail_cut(&kept(n.min(source.len())), room / 3);
    let what = tail_cut(&what, room.saturating_sub(wide(&source) + 2));
    let gap = room.saturating_sub(wide(&what) + wide(&source));
    let (mark, named, text) = if picked {
        ("› ", t.accent, t.strong)
    } else {
        ("  ", t.muted, t.text)
    };
    let row = Row::new(
        PAD,
        vec![
            Span::styled(mark, t.accent),
            Span::styled(cell(kind, KIND), named),
            Span::styled(what, text),
            Span::raw(" ".repeat(gap)),
            Span::styled(source, t.muted),
        ],
    )
    .on(Listed::Item(item));
    if picked {
        row.fill(0, across, t.picked)
    } else {
        row
    }
}

/// What a line says of run `n`, which `does` this, and its bot, where and
/// when; nothing of a run that isn't listed any more.
fn of_run(app: &App, n: u64, does: &str) -> (String, Vec<String>) {
    let Some(r) = app.runs.iter().find(|r| r.number == n) else {
        return (String::new(), Vec::new());
    };
    let place = place(&r.channel, &app.leads_chat());
    let source = vec![clean(&r.bot), place, clock(r.updated_at_ms)];
    (format!("run #{n} {does}"), source)
}

/// The selected item in full: an ask's card, under the message if it's a
/// mention, or an interrupted run.
fn detail(
    app: &App,
    t: &Theme,
    selected: Option<Item>,
    width: u16,
    room: Room,
    most: usize,
) -> Vec<Row> {
    match selected {
        Some(Item::Ask(_)) => {
            let Some(a) = app.card() else {
                return Vec::new();
            };
            match Quoted::of(app, a) {
                Some(said) => under_its_message(app, t, (a, &said), width, room, most),
                None => card(app, a, t, width, room, most),
            }
        }
        Some(Item::Starting(n)) => {
            let Some(run) = app.runs.iter().find(|r| r.number == n) else {
                return Vec::new();
            };
            let held = format!(
                "{}'s run #{n} {} has started Claude Code, which says nothing.",
                clean(&run.bot),
                at_place(&run.channel, &app.leads_chat())
            );
            let mut rows = said(&held, t.strong, width);
            rows.extend(said(forge::runs::DOESNT_START, t.muted, width));
            rows
        }
        Some(Item::Run(n)) => {
            let Some(run) = app.runs.iter().find(|r| r.number == n) else {
                return Vec::new();
            };
            let stopped = format!(
                "{}'s run #{n} {} stopped when Forge did.",
                clean(&run.bot),
                at_place(&run.channel, &app.leads_chat())
            );
            let resuming = "Resuming goes on from its last finished step; a step that may have \
                            run shows as unknown on the factory's runs. Discarding ends it.";
            let mut rows = said(&stopped, t.strong, width);
            rows.extend(said(resuming, t.muted, width));
            rows
        }
        None => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::screen;
    use crate::tui::app::{App, Focus, Msg, Screen};
    use crate::tui::keys::asks::tests::{ask, show};
    use crate::tui::keys::tests::{run, with_bots};
    use forge_proto::{
        ApprovalInfo, ApprovalStatus, Ask, AskedFolder, RunStartAsk, RunStatus, Trust,
    };

    fn request(id: u64) -> ApprovalInfo {
        ApprovalInfo {
            id,
            status: ApprovalStatus::Pending,
            run: None,
            requested_by: "developer".into(),
            channel: Some("all".into()),
            ask: Ask::RunStart(RunStartAsk {
                tainted: false,
                bot: "lead".into(),
                by: "developer".into(),
                channel: "all".into(),
                run: 1,
                text: "@lead is CSV what customers want?".into(),
                trust: Trust::Bot,
                model: Some("sonnet".into()),
                project: Some("csv-export".into()),
                folder: Some(AskedFolder {
                    name: "shop".into(),
                    linked: true,
                }),
            }),
            answer: None,
            created_at_ms: 0,
        }
    }

    fn waiting(asks: Vec<ApprovalInfo>, interrupted: &[u64]) -> App {
        let mut app = with_bots();
        app.update(Msg::Runs(
            interrupted
                .iter()
                .map(|n| run(*n, "all", RunStatus::Interrupted))
                .collect(),
        ));
        show(&mut app, asks);
        app.screen = Screen::Waiting;
        app.focus = Focus::Within;
        app
    }

    #[test]
    fn waiting_lists_by_kind_with_the_selected_item_in_full() {
        let app = waiting(
            vec![request(2), ask(3, "all", "cargo test", &["cargo test"])],
            &[5],
        );
        for (width, height) in [(120, 40), (80, 24), (60, 20)] {
            let shown = screen(&app, width, height);
            let counts = shown.lines().filter(|row| row.contains("◆ 3 waiting"));
            assert_eq!(counts.count(), 1, "in the header: {shown}");
            let mut side = shown.lines().filter_map(|row| row.split('│').next());
            let side = side.find(|row| row.contains("◆ waiting"));
            assert!(
                side.is_none_or(|row| row.trim_end().ends_with("waiting")),
                "{shown}"
            );
            assert!(shown.contains("› permission"), "{width}×{height}:\n{shown}");
            assert!(shown.contains("n  deny"), "{width}×{height}:\n{shown}");
            assert!(shown.contains("run start"), "{width}×{height}:\n{shown}");
            assert!(
                shown.contains("interrupted  run #5"),
                "{width}×{height}:\n{shown}"
            );
            // The selected ask's card, with its answers.
            assert!(shown.contains("$ cargo test"), "{width}×{height}:\n{shown}");
        }
        let wide = screen(&app, 120, 40);
        assert!(
            wide.contains("› ◆ waiting"),
            "the sidebar marks it:\n{wide}"
        );
        let wider = screen(&app, 150, 40);
        assert!(wider.contains("developer · lead's chat"), "{wider}");
    }

    #[test]
    fn a_long_list_shrinks_around_the_selected_item_so_its_answers_show() {
        let asks: Vec<ApprovalInfo> = (1..=8)
            .map(|id| ask(id, "all", &format!("cargo test {id}"), &["cargo test …"]))
            .collect();
        let mut app = waiting(asks, &[]);
        for _ in 0..5 {
            crate::tui::keys::tests::press(&mut app, ratatui::crossterm::event::KeyCode::Down);
        }
        let shown = screen(&app, 60, 20);
        let picked = shown.lines().find(|row| row.contains('›'));
        let picked = picked.unwrap_or_else(|| panic!("none picked:\n{shown}"));
        assert!(picked.contains("run `cargo test 6`"), "{shown}");
        assert!(shown.contains("$ cargo test 6"), "its card:\n{shown}");
        assert!(shown.contains("n  deny"), "its answers:\n{shown}");
    }

    /// The first of a kind names it, a list too long for its place counts
    /// the rest, and a click on the count goes on to them.
    #[test]
    fn a_long_list_names_each_kind_once_and_counts_what_it_leaves_out() {
        use crate::tui::mouse::tests::click_on;
        let mut asks: Vec<ApprovalInfo> = (1..=20)
            .map(|id| ask(id, "all", &format!("cargo test {id}"), &["cargo test …"]))
            .collect();
        asks.push(request(21));
        let mut app = waiting(asks, &[5]);
        app.update(Msg::Resized {
            width: 80,
            height: 24,
        });
        for above in [false, true, true] {
            let shown = screen(&app, 80, 24);
            assert_eq!(shown.matches("permission").count(), 1, "{shown}");
            let count = shown.lines().find(|row| row.contains(" more"));
            let count = count.unwrap_or_else(|| panic!("no count:\n{shown}"));
            assert_eq!(count.contains('↑'), above, "{count}");
            let before = app.waiting_selected();
            click_on(&mut app, " more");
            assert_ne!(app.waiting_selected(), before, "{count}");
        }
    }

    /// Two asks in a small terminal: the other one is counted in the gap
    /// above the selected one's card.
    #[test]
    fn a_list_with_no_row_to_spare_still_says_theres_more() {
        let asks = |id| ask(id, "all", &format!("cargo test {id}"), &["cargo test …"]);
        let mut app = waiting(vec![asks(1), asks(2)], &[]);
        for (picked, more) in [(1, "↓ 1 more"), (2, "↑ 1 more")] {
            let shown = screen(&app, 80, 17);
            let at = |text: &str| shown.lines().position(|row| row.contains(text));
            let list = at(&format!("run `cargo test {picked}`"));
            assert_eq!(at(more), list.map(|row| row + 1), "{shown}");
            assert!(shown.contains("n  deny"), "its answers:\n{shown}");
            crate::tui::keys::tests::press(&mut app, ratatui::crossterm::event::KeyCode::Down);
        }
        let roomy = screen(&app, 120, 40);
        assert!(!roomy.contains(" more"), "both show:\n{roomy}");
    }

    #[test]
    fn a_run_whose_claude_code_doesnt_start_says_where_to_look() {
        let mut app = waiting(Vec::new(), &[]);
        let mut held = run(113, "all", RunStatus::Waiting);
        held.wait_reason = Some(forge_proto::WaitReason::Start);
        app.update(Msg::Runs(vec![held]));
        for (width, height) in [(120, 40), (80, 24), (60, 20)] {
            let shown = super::super::tests::flat(&screen(&app, width, height));
            for says in [
                "› not started run #113 waits",
                "which says nothing",
                "macOS may be asking you about it",
                "once Claude Code starts.",
            ] {
                assert!(shown.contains(says), "{width}: {says}\n{shown}");
            }
        }
    }

    #[test]
    fn a_selected_request_says_what_approving_does() {
        let mut app = waiting(vec![request(2)], &[]);
        app.drawn(std::time::Instant::now());
        let shown = super::super::tests::flat(&screen(&app, 120, 40));
        assert!(
            shown.contains("developer asks lead for work in lead's chat"),
            "{shown}"
        );
        assert!(shown.contains("y start it"), "{shown}");
        assert!(
            shown.contains(
                "starts lead on sonnet in lead's chat, for csv-export in your checkout of shop \
                 reads it as developer's words, not yours"
            ),
            "{shown}"
        );
    }

    #[test]
    fn a_tainted_runs_request_and_mention_are_marked() {
        let mut tainted = request(2);
        if let Ask::RunStart(r) = &mut tainted.ask {
            r.tainted = true;
        }
        let mut mention = crate::tui::keys::asks::tests::mention_ask(3);
        if let Ask::Mention(m) = &mut mention.ask {
            m.tainted = true;
        }
        let mut app = waiting(vec![tainted, mention], &[]);
        app.drawn(std::time::Instant::now());
        let shown = super::super::tests::flat(&screen(&app, 120, 40));
        assert!(
            shown.contains(
                "! developer had read content from outside: lead would count as having \
                 read it too"
            ),
            "{shown}"
        );
        assert!(
            shown.contains("! asks lead for work in lead's chat"),
            "the list marks it:\n{shown}"
        );
        crate::tui::keys::tests::press(&mut app, ratatui::crossterm::event::KeyCode::Down);
        let shown = super::super::tests::flat(&screen(&app, 120, 40));
        assert!(
            shown.contains("! developer had read content from outside"),
            "{shown}"
        );
        assert!(shown.contains("! mentioned you in lead's chat"), "{shown}");
    }

    #[test]
    fn a_selected_proposal_shows_what_it_adds_to_bot_toml() {
        let proposal = ApprovalInfo {
            ask: Ask::Proposal(forge_proto::ProposalAsk {
                bot: "developer".into(),
                file: "bots/developer/bot.toml".into(),
                rules: vec!["cargo test".into(), "\u{1b}[2Jls".into()],
                from_approval: 1,
            }),
            ..request(2)
        };
        let mut app = waiting(vec![proposal], &[]);
        app.drawn(std::time::Instant::now());
        let shown = super::super::tests::flat(&screen(&app, 120, 40));
        assert!(shown.contains("› proposal"), "{shown}");
        assert!(
            shown.contains("developer proposes a rule for the team"),
            "{shown}"
        );
        assert!(shown.contains("bots/developer/bot.toml"), "{shown}");
        assert!(shown.contains("+ cargo test = always"), "{shown}");
        assert!(!shown.contains('\u{1b}'), "cleaned: {shown}");
        assert!(shown.contains("y accept it"), "{shown}");
        assert!(shown.contains("n reject it"), "{shown}");
    }

    #[test]
    fn a_selected_skill_change_shows_its_diff_and_its_keys() {
        let change = crate::tui::keys::asks::tests::skill_change_ask(3);
        let mut app = waiting(vec![change], &[]);
        app.drawn(std::time::Instant::now());
        let text = screen(&app, 120, 40);
        let shown = super::super::tests::flat(&text);
        assert!(shown.contains("› proposal"), "{shown}");
        assert!(
            shown.contains("qa proposes a change to the skill test-design"),
            "{shown}"
        );
        assert!(
            shown.contains("6 + Seed the test database first."),
            "{shown}"
        );
        assert!(shown.contains("e edit it"), "{shown}");

        // A diff longer than the screen leaves room for the answers.
        let mut long = crate::tui::keys::asks::tests::skill_change_ask(3);
        if let Ask::SkillChange(s) = &mut long.ask {
            s.diff = (1..=40)
                .map(|n| forge_proto::DiffLine {
                    kind: forge_proto::DiffKind::Added,
                    line: n,
                    text: format!("line {n}"),
                })
                .collect();
        }
        let mut app = waiting(vec![long], &[]);
        app.drawn(std::time::Instant::now());
        let text = screen(&app, 80, 24);
        let shown = super::super::tests::flat(&text);
        for said in [
            "› proposal",
            "1 + line 1",
            "more lines of this request",
            "n reject it",
        ] {
            assert!(shown.contains(said), "{said}:\n{text}");
        }
    }

    /// A brief shows the file it makes, why, its lines, whether a file has
    /// its name now, and what accepting does.
    #[test]
    fn a_selected_brief_shows_its_text_and_what_accepting_does() {
        let mut brief = crate::tui::keys::asks::tests::skill_change_ask(4);
        brief.ask = Ask::Brief(forge_proto::BriefAsk {
            bot: "lead".into(),
            name: "csv-export".into(),
            file: "knowledge/briefs/csv-export.md".into(),
            reason: "you asked for CSV export".into(),
            tainted: true,
            diff: vec![forge_proto::DiffLine {
                kind: forge_proto::DiffKind::Added,
                line: 1,
                text: "# CSV export".into(),
            }],
            more: 0,
            stale: true,
        });
        let mut app = waiting(vec![brief], &[]);
        app.drawn(std::time::Instant::now());
        let text = screen(&app, 120, 40);
        let shown = super::super::tests::flat(&text);
        for said in [
            "› proposal",
            "lead proposes the brief csv-export",
            "! from a run that read content from outside",
            "file knowledge/briefs/csv-export.md",
            "reason you asked for CSV export",
            "1 + # CSV export",
            "! A file has its name now: accepting is refused",
            "accept writes it there, uncommitted",
            "y accept it",
            "e edit it",
            "n reject it",
        ] {
            assert!(shown.contains(said), "{said}:\n{text}");
        }
    }

    #[test]
    fn nothing_waiting_says_so() {
        let app = waiting(Vec::new(), &[]);
        let shown = screen(&app, 80, 24);
        assert!(shown.contains("Nothing waits on you."), "{shown}");
    }

    /// What an item wants shows whole as long as it can: when, then where
    /// it was asked give way, never cut in the middle.
    #[test]
    fn what_an_item_wants_goes_before_when_and_where() {
        let line = "cargo test --workspace --locked";
        let app = waiting(vec![ask(3, "shop", line, &["cargo test"])], &[]);
        for (width, source) in [(164, "developer · #shop · "), (108, "developer")] {
            let shown = screen(&app, width, 40);
            let row = shown.lines().find(|l| l.contains("› permission")).unwrap();
            assert!(
                row.contains("run `cargo test --workspace --locked`"),
                "{row}"
            );
            assert!(row.contains(source) && !row.contains('…'), "{width}: {row}");
        }
    }
}
