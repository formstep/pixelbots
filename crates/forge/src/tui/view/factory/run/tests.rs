//! A run that's picked on the factory page.

use crate::tui::app::{App, Msg};
use crate::tui::factory::Item;
use crate::tui::keys::asks::tests::{ask, budget_ask};
use crate::tui::mouse::tests::click_on;
use crate::tui::view::factory::tests::{NARROW, REVIEWED, WIDE, in_order, on, says};
use crate::tui::view::tests::{flat, screen, step};
use forge_proto::{RunDetail, StepInfo, StepKind, StepStatus};

/// The page with run `number` picked, and in full where it's narrow, its
/// `steps` read and its whole reply.
fn read(number: u64, size: (u16, u16), steps: Vec<StepInfo>, said: Option<&str>) -> App {
    let mut app = on(&Item::Run(number), size);
    app.factory.open = true;
    let run = app.run_numbered(number).expect("listed").clone();
    app.update(Msg::Run(Box::new(RunDetail {
        run,
        steps,
        config_snapshot: "a1c4e02".into(),
        workspace: None,
        said: said.map(Into::into),
    })));
    app
}

fn drawn(app: &App) -> String {
    screen(app, app.panes.width, app.panes.height)
}

fn tested(times: u32) -> Vec<StepInfo> {
    let run = |n| {
        let does = format!("run_command cargo test -p part-{n}");
        let kind = StepKind::ToolCall;
        step(n, kind, Some("run_command"), &does, StepStatus::Failed)
    };
    (1..=times).map(run).collect()
}

/// Why it failed, what it was asked and what it did last, the newest first.
#[test]
fn a_failed_run_says_why_and_what_it_did_last() {
    let app = read(150, NARROW, tested(12), None);
    let text = drawn(&app);
    in_order(
        &text,
        &[
            "ops · run #150 failed",
            "asked put the docs online",
            "took 12 min",
            "cargo test exited 101",
            "newest steps",
            "cargo test -p part-12",
            "cargo test -p part-11",
            "cargo test -p part-5",
        ],
    );
    assert!(
        !text.contains("part-4"),
        "all of them are a key away: {text}"
    );
    let wide = drawn(&read(150, WIDE, tested(2), None));
    says(&wide, &["run #150 asked put the docs online"]);
}

/// Until its steps are read, that they're being read.
#[test]
fn a_run_not_yet_read_says_so() {
    let mut app = on(&Item::Run(150), WIDE);
    app.detail = None;
    says(&drawn(&app), &["newest steps loading…"]);
    let app = read(150, WIDE, Vec::new(), None);
    assert!(!drawn(&app).contains("newest steps"), "it did none");
}

/// Steps that can't be read aren't loading: it says why, here and among
/// the runs.
#[test]
fn a_run_that_cant_be_read_says_why() {
    let mut app = on(&Item::Run(150), WIDE);
    app.detail = None;
    let why = || "the store is\u{1b}[2J gone".to_string();
    app.update(Msg::RunUnread {
        run: 149,
        why: why(),
    });
    says(&drawn(&app), &["newest steps loading…"]);
    app.update(Msg::RunUnread {
        run: 150,
        why: why(),
    });
    says(
        &drawn(&app),
        &["newest steps can't be read: the store is gone"],
    );
    app.go_to_run(150);
    says(
        &drawn(&app),
        &["its steps can't be read: the store is gone"],
    );
}

/// A reply that isn't the one the line tells of is there from its start.
#[test]
fn a_newer_reply_is_whole() {
    let newer = "It isn't fine. The commit is reverted.";
    let text = drawn(&read(153, WIDE, Vec::new(), Some(newer)));
    says(&text, &[newer]);
    let greets = format!("Hi! {REVIEWED}");
    let mut app = read(153, WIDE, Vec::new(), Some(&greets));
    let mut runs = app.runs.clone();
    let run = runs.iter_mut().find(|r| r.number == 153);
    run.expect("listed").said = Some(greets.clone());
    app.update(Msg::Runs(runs));
    let text = drawn(&app);
    says(&text, &["has a test now."]);
    // Its line says both, so the detail says neither again.
    assert_eq!(text.matches("Hi! The commit is").count(), 1, "{text}");
    assert_eq!(text.matches("The commit is").count(), 1, "{text}");
}

/// What came of a run is its bot's own words: all of them where its line
/// isn't there to say the first ones.
#[test]
fn a_done_run_goes_on_where_its_line_stops() {
    let whole = format!("{REVIEWED}\n- It's documented.");
    let steps = || tested(1);
    let wide = drawn(&read(153, WIDE, steps(), Some(&whole)));
    says(
        &wide,
        &[
            "routine review-on-commit",
            "has a test now.",
            "It's documented.",
        ],
    );
    assert_eq!(wide.matches("The commit is").count(), 1, "{wide}");
    assert!(!wide.contains("newest steps"), "it's done: {wide}");
    let narrow = drawn(&read(153, NARROW, steps(), Some(&whole)));
    in_order(
        &narrow,
        &[
            "reviewer · run #153 completed",
            "The commit is fine as it is.",
            "It's documented.",
        ],
    );
}

#[test]
fn a_run_summary_and_its_selected_detail_never_reverse_struck_words() {
    for size in [WIDE, (120, 40), NARROW, (60, 20)] {
        let source = "~~Ship today~~";
        let mut app = read(153, size, Vec::new(), Some(source));
        let mut runs = app.runs.clone();
        runs.iter_mut().find(|run| run.number == 153).unwrap().said = Some(source.into());
        app.update(Msg::Runs(runs));
        let text = drawn(&app);
        assert!(text.contains(source), "{size:?}: {text}");
        assert_eq!(
            text.matches("Ship today").count(),
            1,
            "the list and detail complement each other: {text}"
        );
    }
}

/// Beside its line, the detail starts after the struck words; alone, it has
/// them all, struck.
#[test]
fn a_run_never_shows_half_of_what_was_struck_as_if_it_stood() {
    let source = "~~Ship **today.** Not tomorrow.~~ Wait for review.";
    let struck = "~~Ship today. Not tomorrow.~~";
    for size in [WIDE, (120, 40), NARROW, (60, 20)] {
        let mut app = read(153, size, Vec::new(), Some(source));
        let mut runs = app.runs.clone();
        runs.iter_mut().find(|run| run.number == 153).unwrap().said = Some(source.into());
        app.update(Msg::Runs(runs));
        let text = drawn(&app);
        assert_eq!(text.matches(struck).count(), 1, "{size:?}: {text}");
        assert_eq!(text.matches("Not tomorrow").count(), 1, "{size:?}: {text}");
        says(&text, &["Wait for review."]);
    }
}

/// What a waiting run asks of you, so that you know before you go there.
#[test]
fn a_run_that_asks_you_says_what() {
    let mut app = read(151, WIDE, Vec::new(), None);
    let mut asked = ask(7, "all", "git push origin", &[]);
    asked.run = Some(151);
    let mut others = ask(8, "all", "rm -r docs", &[]);
    others.run = Some(152);
    app.update(Msg::Asks(vec![others, asked]));
    let text = flat(&drawn(&app));
    assert!(text.contains("asks to"), "{text}");
    assert!(text.contains("git push origin"), "{text}");
    assert!(!text.contains("rm -r docs"), "another run's: {text}");
    let mut budget = budget_ask(9, "all");
    budget.run = Some(151);
    app.update(Msg::Asks(vec![budget]));
    let text = flat(&drawn(&app));
    assert!(text.contains("asks reached "), "{text}");
}

/// What it read from outside, and which card it's for, a click from it.
#[test]
fn a_run_says_what_tainted_it_and_opens_its_card() {
    use crate::tui::board::tests::{arrives, board};
    let mut app = on(&Item::Run(150), WIDE);
    let mut runs = app.runs.clone();
    runs[3].tainted = true;
    runs[3].taint_sources = vec!["a web page".into()];
    runs[3].card = Some(61);
    runs[3].card_title = Some("Export endpoint".into());
    app.update(Msg::Runs(runs));
    says(&drawn(&app), &["a web page", "card #61 Export endpoint"]);
    arrives(&mut app, board());
    click_on(&mut app, "card     #61");
    assert_eq!(app.card_page(), Some(61));
}

#[test]
fn asked_previews_read_words_without_changing_the_original_ask() {
    use crate::tui::view::{Theme, panes::Shown};
    let app = read(149, WIDE, Vec::new(), None);
    let mut run = app.run_numbered(149).unwrap().clone();
    run.card = None;
    run.routine = None;
    let source = "@developer **Why** [now](https://example.com)?\n- ~~not yet~~";
    run.asked = Some(source.into());
    assert_eq!(super::super::work(&app, &run), "Why now? ~~not yet~~");
    let t = Theme::color();
    let rows = super::whole(&app, &run, &t, 80, &Shown::default()).rows(0, (80, 100), &t);
    let text = rows
        .iter()
        .map(|row| row.line.to_string())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(text.contains("asked    Why now? ~~not yet~~"), "{text}");
    assert_eq!(run.asked.as_deref(), Some(source));
}

/// None of what it says is an escape the terminal acts on.
#[test]
fn what_a_run_says_is_drawn_clean() {
    for size in [WIDE, NARROW] {
        for number in [149, 150] {
            let mut app = read(number, size, tested(1), Some("a\u{1b}[2Jb. c\u{1b}[2Jd"));
            let mut runs = app.runs.clone();
            for run in &mut runs {
                run.asked = Some("do\u{1b}[2J it".into());
                run.error = Some("no\u{1b}[2J way".into());
                run.routine = Some("x\u{1b}[2Jy".into());
            }
            app.update(Msg::Runs(runs));
            let text = drawn(&app);
            assert!(!text.contains('\u{1b}') && !text.contains("[2J"), "{text}");
        }
    }
}

/// A long message that asked for a run says how it begins, that there's more
/// of it, and leaves the rows under it to what came of it.
#[test]
fn a_long_ask_leaves_room_for_what_came_of_it() {
    for size in [WIDE, (120, 40), NARROW, (60, 20)] {
        let mut app = read(149, size, Vec::new(), None);
        let mut runs = app.runs.clone();
        let run = runs.iter_mut().find(|r| r.number == 149).expect("listed");
        run.asked = Some(format!("@developer why {}", "is the test red ".repeat(24)));
        app.update(Msg::Runs(runs));
        let text = drawn(&app);
        let asked = text.lines().filter(|l| l.contains("the test"));
        assert_eq!(asked.count(), 3, "{size:?}: {text}");
        let last = text.lines().rfind(|l| l.contains("the test"));
        assert!(last.is_some_and(|l| l.trim_end().ends_with('…')), "{text}");
        says(&text, &["took 12 min", "Both are fixed."]);
    }
}
