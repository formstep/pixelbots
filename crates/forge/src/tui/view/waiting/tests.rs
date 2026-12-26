//! What waits on you as drawn: the lit item whole, the others whole where
//! they fit, and what's out of view counted.

use crate::tui::app::{App, Msg};
use crate::tui::keys::asks::tests::{ask, mention_ask, settle, show, skill_change_ask};
use crate::tui::keys::tests::{press, run, with_bots};
use crate::tui::mouse::tests::click_on;
use crate::tui::settling::CARD_HEIGHT;
use crate::tui::view::tests::{flat, screen};
use crate::tui::waiting::Item;
use forge_proto::{
    ApprovalInfo, ApprovalStatus, Ask, AskedFolder, RunStartAsk, RunStatus, Trust, WaitReason,
};
use ratatui::crossterm::event::KeyCode;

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

/// `number` asks to run a test each, the first the oldest.
fn tests_to_run(number: u64) -> Vec<ApprovalInfo> {
    let asks = (1..=number).map(|id| {
        let mut asked = ask(id, "shop", &format!("cargo test {id}"), &["cargo test …"]);
        asked.created_at_ms = i64::try_from(id).expect("few");
        asked
    });
    asks.collect()
}

/// Waiting with `asks`, the keys on the first and settled there.
fn waiting(asks: Vec<ApprovalInfo>, interrupted: &[u64]) -> App {
    let mut app = with_bots();
    let runs = interrupted
        .iter()
        .map(|n| run(*n, "all", RunStatus::Interrupted));
    app.update(Msg::Runs(runs.collect()));
    show(&mut app, asks);
    app.open_waiting();
    settle(&mut app);
    app
}

/// `app` in a terminal this big.
fn drawn(app: &mut App, width: u16, height: u16) -> String {
    app.update(Msg::Resized { width, height });
    screen(app, width, height)
}

/// The words of the drawing on one line, whatever they're wrapped to.
fn words(app: &mut App, width: u16, height: u16) -> String {
    flat(&drawn(app, width, height))
}

#[test]
fn every_kind_of_what_waits_stands_there_the_lit_one_whole() {
    let mut late = request(2);
    late.created_at_ms = 10;
    let asked = ask(3, "shop", "cargo test", &["cargo test"]);
    let mut app = waiting(vec![late, asked], &[5]);
    for (width, height) in [(120, 40), (80, 24), (60, 20)] {
        let shown = drawn(&mut app, width, height);
        let lit = shown.lines().find(|row| row.contains(" › "));
        assert!(lit.is_some(), "{width}×{height}:\n{shown}");
        assert_eq!(shown.contains("◆ 3 waiting"), width < 110, "{shown}");
    }
    let shown = drawn(&mut app, 120, 60);
    for says in [
        "$ cargo test",
        "n  deny",
        "asks lead for work",
        "Run #5 stopped",
    ] {
        assert!(shown.contains(says), "{says}:\n{shown}");
    }
}

/// The lit ask takes the room it needs, and the others what's left.
#[test]
fn a_long_list_shrinks_around_the_lit_ask_so_its_answers_show() {
    let mut app = waiting(tests_to_run(8), &[]);
    drawn(&mut app, 60, 20);
    for _ in 0..5 {
        press(&mut app, KeyCode::Down);
    }
    let shown = drawn(&mut app, 60, 20);
    assert!(shown.contains("$ cargo test 6"), "its card:\n{shown}");
    assert!(shown.contains("n  deny"), "its answers:\n{shown}");
    assert_eq!(shown.matches("n  deny").count(), 1, "alone:\n{shown}");
    assert!(shown.contains("↑ 5 more"), "{shown}");
    assert!(shown.contains("↓ 2 more"), "{shown}");
}

/// An ask that doesn't fit under the lit one is its first row alone.
#[test]
fn every_ask_is_whole_or_its_first_row() {
    let mut app = waiting(tests_to_run(3), &[]);
    for height in 20..70 {
        let shown = drawn(&mut app, 80, height);
        let heads = shown.matches("developer · shop").count();
        let whole = shown.matches("edit the command first").count();
        let commands = shown.matches("$ cargo test").count();
        assert_eq!(whole, commands, "{height}:\n{shown}");
        assert!(heads >= whole && whole >= 1, "{height}:\n{shown}");
        let counted = (1..3).find(|n| shown.contains(&format!("↓ {n} more")));
        assert_eq!(heads + counted.unwrap_or(0), 3, "{height}:\n{shown}");
    }
}

/// What Forge says itself gives way from its end where it doesn't fit, and
/// says so. Its keys act, so they show, and so does what it is.
#[test]
fn forges_own_words_give_way_and_the_keys_never_do() {
    let interrupted = |n| run(n, "all", RunStatus::Interrupted);
    let mut not_started = run(5, "all", RunStatus::Waiting);
    not_started.wait_reason = Some(WaitReason::Start);
    let kinds: [(_, _, _, &[&str], _); 2] = [
        (
            interrupted(5),
            Item::Run(5),
            "◆ was interrupted",
            &["r  resume it", "d  discard it"],
            "Discarding ends it.",
        ),
        (
            not_started,
            Item::Starting(5),
            "◆ isn't started yet",
            &["^c stop it"],
            "once Claude Code starts.",
        ),
    ];
    for (waits, item, title, keys, last_words) in kinds {
        // One before it and one after, which are counted where it's alone.
        let mut app = waiting(Vec::new(), &[]);
        let around = [interrupted(4), waits, interrupted(6)];
        app.update(Msg::Runs(around.into()));
        app.pick_item(item);
        let mut cut = 0;
        for width in [60, 80] {
            // In a shorter one they don't act either.
            for height in CARD_HEIGHT..30 {
                let shown = drawn(&mut app, width, height);
                assert!(shown.contains(title), "{height}:\n{shown}");
                for key in keys {
                    assert!(shown.contains(key), "{height}: {key}\n{shown}");
                }
                // Those around it say the same where they fit too.
                let mut rows = shown.lines().skip_while(|row| !row.contains(" › "));
                let its = rows.by_ref().take_while(|row| !row.contains(keys[0]));
                let its: Vec<&str> = its.collect();
                let whole = flat(&its.join("\n")).contains(last_words);
                let says_so = its.iter().any(|row| row.trim_end().ends_with('…'));
                assert_ne!(whole, says_so, "{height}:\n{shown}");
                cut += usize::from(!whole);
            }
        }
        assert!(cut > 0, "{title}");
    }
}

/// What `y` lets go on is what you say yes to.
#[test]
fn the_runs_that_may_go_on_show_however_short_the_page_is() {
    let mut app = waiting(Vec::new(), &[]);
    app.update(Msg::Runs(vec![crate::tui::after_limit::tests::may(
        4, "all",
    )]));
    for height in CARD_HEIGHT..24 {
        let shown = drawn(&mut app, 60, height);
        let which = "developer in the factory's chat";
        assert!(shown.contains(which), "{height}:\n{shown}");
        assert!(shown.contains("y  go on"), "{height}:\n{shown}");
    }
}

/// A click on the count goes on to those it counts.
#[test]
fn a_click_on_the_count_goes_on() {
    let mut app = waiting(tests_to_run(20), &[]);
    for above in [false, true, true] {
        let shown = drawn(&mut app, 80, 24);
        assert_eq!(shown.contains("↑ "), above, "{shown}");
        let before = app.waiting_selected();
        click_on(&mut app, " more");
        assert_ne!(app.waiting_selected(), before, "{shown}");
    }
}

#[test]
fn a_run_whose_claude_code_doesnt_start_says_where_to_look() {
    let mut app = waiting(Vec::new(), &[]);
    let mut held = run(113, "all", RunStatus::Waiting);
    held.wait_reason = Some(WaitReason::Start);
    app.update(Msg::Runs(vec![held]));
    for (width, height) in [(120, 40), (80, 24), (60, 20)] {
        let shown = words(&mut app, width, height);
        for says in [
            "Run #113 has started Claude Code",
            "which says nothing",
            "macOS may be asking you about it",
            "once Claude Code starts.",
        ] {
            assert!(shown.contains(says), "{width}: {says}\n{shown}");
        }
    }
}

#[test]
fn a_request_for_work_says_what_approving_does() {
    let shown = words(&mut waiting(vec![request(2)], &[]), 120, 40);
    for says in [
        "asks lead for work",
        "y start it",
        "starts lead on sonnet in the factory's chat, for csv-export · in your checkout of shop",
        "reads it as developer's words, not yours",
    ] {
        assert!(shown.contains(says), "{says}: {shown}");
    }
}

#[test]
fn a_tainted_runs_request_and_mention_are_marked() {
    let mut tainted = request(2);
    if let Ask::RunStart(r) = &mut tainted.ask {
        r.tainted = true;
    }
    let mut mention = mention_ask(3);
    if let Ask::Mention(m) = &mut mention.ask {
        m.tainted = true;
    }
    let shown = words(&mut waiting(vec![tainted], &[]), 120, 40);
    let says = "! developer had read content from outside: lead would count as having read it too";
    assert!(shown.contains(says), "{shown}");
    let shown = words(&mut waiting(vec![mention], &[]), 120, 40);
    let says = "! developer had read content from outside";
    assert!(shown.contains(says), "{shown}");
}

#[test]
fn a_proposal_shows_what_it_adds_to_bot_toml() {
    let proposal = ApprovalInfo {
        ask: Ask::Proposal(forge_proto::ProposalAsk {
            bot: "developer".into(),
            file: "bots/developer/bot.toml".into(),
            rules: vec!["cargo test".into(), "\u{1b}[2Jls".into()],
            from_approval: 1,
        }),
        ..request(2)
    };
    let shown = words(&mut waiting(vec![proposal], &[]), 120, 40);
    for says in [
        "proposes a rule for the team",
        "bots/developer/bot.toml",
        "+ cargo test = always",
        "y accept it",
        "n reject it",
    ] {
        assert!(shown.contains(says), "{says}: {shown}");
    }
    assert!(!shown.contains('\u{1b}'), "cleaned: {shown}");
}

#[test]
fn a_skill_change_shows_its_diff_and_its_keys() {
    let shown = words(&mut waiting(vec![skill_change_ask(3)], &[]), 120, 40);
    for says in [
        "proposes a change to the skill test-design",
        "6 + Seed the test database first.",
        "e edit it",
    ] {
        assert!(shown.contains(says), "{says}: {shown}");
    }

    // A diff longer than the screen leaves room for the answers.
    let mut long = skill_change_ask(3);
    if let Ask::SkillChange(s) = &mut long.ask {
        s.diff = (1..=40)
            .map(|n| forge_proto::DiffLine {
                kind: forge_proto::DiffKind::Added,
                line: n,
                text: format!("line {n}"),
            })
            .collect();
    }
    let shown = words(&mut waiting(vec![long], &[]), 80, 24);
    for says in [
        "1 + line 1",
        "more lines · forge approval show",
        "n reject it",
    ] {
        assert!(shown.contains(says), "{says}: {shown}");
    }
}

/// A brief shows the file it makes, why, its lines, whether a file has
/// its name now, and what accepting does.
#[test]
fn a_brief_shows_its_text_and_what_accepting_does() {
    let mut brief = skill_change_ask(4);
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
    let shown = words(&mut waiting(vec![brief], &[]), 120, 40);
    for says in [
        "proposes the brief csv-export",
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
        assert!(shown.contains(says), "{says}: {shown}");
    }
}

#[test]
fn nothing_waiting_says_so() {
    let mut app = waiting(Vec::new(), &[]);
    let shown = drawn(&mut app, 80, 24);
    assert!(shown.contains("Nothing waits for you."), "{shown}");
    assert!(shown.contains("Write to lead · @ another bot"), "{shown}");
}

/// Only the lit ask has its keys in the accent, and only while the keys are
/// in the page.
#[test]
fn only_the_lit_ask_shows_that_its_keys_act() {
    use crate::tui::app::Focus;
    use crate::tui::theme::Theme;
    use crate::tui::view::tests::buffer;
    let t = Theme::color();
    let accented = |app: &App| {
        let drawn = buffer(app, &t, 120, 60);
        let rows = drawn.content().chunks(120);
        let keys = rows.filter(|row| {
            let text: String = row.iter().map(ratatui::buffer::Cell::symbol).collect();
            let at = text.find("n  deny").map(|at| text[..at].chars().count());
            at.is_some_and(|at| Some(row[at].fg) == t.accent.fg)
        });
        keys.count()
    };
    let mut app = waiting(tests_to_run(2), &[]);
    drawn(&mut app, 120, 60);
    assert_eq!(accented(&app), 1);
    app.put_keys(Focus::Navigating);
    assert_eq!(accented(&app), 0);
}
