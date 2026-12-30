//! What goes on in the factory, as its lines say it.

use crate::tui::app::{App, Msg, Part};
use crate::tui::factory::Item;
use crate::tui::mouse::tests::click_on;
use crate::tui::stands;
use crate::tui::view::factory::tests::{NARROW, WIDE, WIDEST, acme, in_order, on, says, usage};
use crate::tui::view::tests::{beside, flat, screen};
use forge_proto::{RunStatus, RunSummary, WaitReason};

/// The page of [`acme`] in a window `size` big.
fn page((width, height): (u16, u16)) -> App {
    let mut app = acme();
    app.update(Msg::Resized { width, height });
    app
}

fn drawn(app: &App) -> String {
    screen(app, app.panes.width, app.panes.height)
}

/// [`acme`], with `change` made to its run `number`.
fn with(number: u64, change: impl FnOnce(&mut RunSummary)) -> App {
    let mut app = page(NARROW);
    let mut runs = app.runs.clone();
    let run = runs.iter_mut().find(|r| r.number == number);
    change(run.expect("listed"));
    app.update(Msg::Runs(runs));
    app
}

/// The line of `bot`'s run in the list.
fn line(app: &App, bot: &str) -> String {
    let text = drawn(app);
    let mut lines = text.lines().map(flat);
    let found = lines.find(|l| format!(" {l}").contains(&format!(" {bot} ")));
    found.unwrap_or_else(|| panic!("no {bot}: {text}"))
}

/// What needs you is on top, and each line says why it's there.
#[test]
fn the_page_says_what_goes_on_the_most_urgent_first() {
    // Beside the sidebar and the detail a title is cut, not what goes on.
    let whole = [
        "◆ designer #62 Export button on the orders page · asks you",
        "● developer #61 Export endpoint GET /orders.csv · 12 min",
    ];
    let cut = [
        "◆ designer #62 Export button on the orde… · asks you",
        "● developer #61 Export endpoint GET /orders… · 12 min",
    ];
    for (size, [designer, developer]) in [(NARROW, whole), (WIDE, cut), (WIDEST, whole)] {
        in_order(
            &drawn(&page(size)),
            &[
                "needs a look",
                "× ops",
                "× heal-incident switched itself off after failing",
                "! sentry needs connecting on this Mac",
                "now",
                designer,
                developer,
                "next",
                "nightly-e2e tomorrow",
                "done lately",
                "✓ reviewer",
                "✓ developer",
                "factory",
                "routines",
                "connections",
                "runs",
                "log",
            ],
        );
    }
    let app = page(NARROW);
    // Each bot has its page, and what was used a view.
    let text = drawn(&app);
    for row in ["bots", "usage"] {
        let its = |line: &str| line.trim_start().starts_with(row);
        assert!(!text.lines().any(its), "{row}: {text}");
    }
    assert!(line(&app, "ops").ends_with(" failed · cargo test exited 101"));
    assert!(line(&app, "nightly-e2e").ends_with(" qa"), "who it starts");
    let came = line(&app, "reviewer");
    assert!(came.ends_with(" The commit is fine as it is."), "{came}");
}

/// What holds a run up is said in its line, by what you can do about it.
#[test]
fn a_run_that_waits_says_what_for() {
    for (why, said) in [
        (None, "asks you"),
        (Some(WaitReason::Permission), "asks you"),
        (Some(WaitReason::Gate), "asks you"),
        (Some(WaitReason::Budget), "asks you"),
        (Some(WaitReason::You), "asks you"),
        // Another bot's answer: it's at work, as everywhere.
        (Some(WaitReason::Question), "12 min"),
        (Some(WaitReason::Provider), "waits for Claude"),
        (Some(WaitReason::GoOn), "can go on"),
        (Some(WaitReason::Start), "Claude Code doesn't start"),
    ] {
        let app = with(152, |run| {
            stands::now(run, RunStatus::Waiting, why);
        });
        let line = line(&app, "developer");
        assert!(line.ends_with(&format!(" · {said}")), "{why:?}: {line}");
        // What waits for Claude asks you nothing, so it has no mark.
        let marked = line.contains('◆') || line.contains('●');
        assert_eq!(marked, why != Some(WaitReason::Provider), "{line}");
    }
    for (status, said) in [
        (RunStatus::Queued, "queued"),
        // As a workflow run that's held (card #180).
        (RunStatus::Suspended, "paused"),
        (RunStatus::Interrupted, "interrupted"),
    ] {
        let app = with(152, |run| stands::now(run, status, None));
        let line = line(&app, "developer");
        assert!(line.ends_with(&format!(" · {said}")), "{line}");
    }
    let app = with(152, |run| run.tainted = true);
    let line = line(&app, "developer");
    assert!(line.ends_with(" · 12 min · ! tainted"), "{line}");
}

/// In a small window what a run is for gives way, then how it stands; that
/// it's tainted is whole.
#[test]
fn a_tainted_run_says_so_whole_in_a_small_window() {
    let small = |why, width| {
        let mut app = with(152, |run| {
            run.tainted = true;
            stands::now(run, RunStatus::Waiting, Some(why));
        });
        app.update(Msg::Resized { width, height: 20 });
        app.pick_item_of_factory(Item::Run(152));
        app
    };
    let mut app = small(WaitReason::Start, 60);
    let said = line(&app, "developer");
    assert!(said.contains(" developer Claude Code doesn"), "{said}");
    assert!(said.ends_with(" · ! tainted"), "{said}");
    // No card's number stands there to click.
    click_on(&mut app, "Claude Code doesn");
    assert_eq!(app.screen, crate::tui::app::Screen::Factory);
    // Nor what nothing but its `…` has room for.
    for width in 50..=64 {
        let said = line(&small(WaitReason::Provider, width), "developer");
        assert!(!said.contains("developer … "), "{width}: {said}");
        assert!(said.ends_with(" · ! tainted"), "{width}: {said}");
    }
}

/// What a run is for is its card, else its routine, else what it was asked,
/// else where.
#[test]
fn a_run_without_a_card_says_what_it_was_asked() {
    let asked = Some("@developer  \nplease look at \u{1b}[31mthe red test\nnow".into());
    let cases: [(Option<&str>, Option<String>, &str); 4] = [
        (Some("nightly-e2e"), asked.clone(), "nightly-e2e"),
        (None, asked, "please look at the red test now"),
        (None, Some("@developer build it".into()), "build it"),
        (None, None, "from the factory's chat"),
    ];
    for (routine, asked, said) in cases {
        let app = with(152, |run| {
            run.card = None;
            run.routine = routine.map(Into::into);
            run.asked = asked;
        });
        let line = line(&app, "developer");
        assert!(line.contains(&format!("developer {said} · ")), "{line}");
    }
}

/// A card is called what the board calls it now; one of another project, whose
/// board isn't loaded, what it was when its run was listed.
#[test]
fn a_runs_card_has_its_title_whichever_board_is_loaded() {
    use crate::tui::board::tests::{arrives, shop_board};
    let mut app = with(152, |run| run.card_title = Some("Its older title".into()));
    let said = line(&app, "developer");
    assert!(said.contains("#61 Its older title · "), "{said}");
    let mut without = shop_board();
    without.cards.retain(|card| card.number != 61);
    arrives(&mut app, without);
    assert_eq!(app.board.info.as_ref().map(|b| b.cards.len()), Some(4));
    let said = line(&app, "developer");
    assert!(said.contains("#61 Its older title · "), "{said}");
    arrives(&mut app, shop_board());
    let said = line(&app, "developer");
    assert!(said.contains("#61 Export endpoint GET"), "{said}");
}

/// An error of many lines is one here, and has no escape of its own.
#[test]
fn an_error_is_said_on_one_line() {
    let app = with(150, |run| {
        run.error = Some("exited 1:\n\u{1b}[2Jno such file".into());
    });
    let said = line(&app, "ops");
    assert!(said.ends_with("failed · exited 1: no such file"), "{said}");
    let app = with(150, |run| run.error = None);
    assert!(line(&app, "ops").ends_with(" failed"));
}

/// A run its bot said nothing of, or that was stopped, says what it was
/// for.
#[test]
fn a_run_without_a_reply_says_what_it_was_for() {
    let app = with(149, |run| run.said = None);
    let text = drawn(&app);
    says(&text, &["why is the test red?"]);
    let app = with(149, |run| stands::now(run, RunStatus::Cancelled, None));
    says(&drawn(&app), &["cancelled · why is the test red?"]);
}

/// Where a group is cut, it says how much more there is and where.
#[test]
fn a_busy_day_says_where_the_rest_is() {
    let mut app = page(NARROW);
    let done = app.runs[0].clone();
    let many = (1..=12).rev().map(|number| RunSummary {
        number,
        ..done.clone()
    });
    app.update(Msg::Runs(many.collect()));
    says(&drawn(&app), &["4 more, in runs"]);
}

/// Once the day's budget is used, that's what to look at, and only there.
#[test]
fn a_used_up_budget_needs_a_look() {
    let mut app = page(NARROW);
    let mut used = usage();
    used.today.tokens = used.daily_tokens;
    app.update(Msg::Usage(Ok(used)));
    let text = drawn(&app);
    in_order(&text, &["needs a look", "! usage 2M of 2M tokens", "now"]);
    assert_eq!(text.matches("usage").count(), 1, "{text}");
}

/// The number of a card goes to it from here as from everywhere; the rest
/// of the line picks the run.
#[test]
fn a_click_on_a_cards_number_opens_the_card() {
    use crate::tui::board::tests::{arrives, board};
    let mut app = page(WIDE);
    click_on(&mut app, "Export endpoint GET");
    assert_eq!(app.factory_item(), Some(Item::Run(152)));
    assert_eq!(app.factory.part, Part::Overview);
    arrives(&mut app, board());
    click_on(&mut app, "#61");
    assert_eq!(app.card_page(), Some(61));
}

/// What a line of the list says, nothing beside it says again.
#[test]
fn nothing_is_said_twice_on_the_page() {
    let once_at = |size, item: &Item, all: &[&str]| {
        // The sidebar names every bot, whatever the page is about.
        let text = drawn(&on(item, size));
        let text = text.lines().map(beside).collect::<Vec<_>>().join("\n");
        for said in all {
            assert_eq!(text.matches(said).count(), 1, "{said} by {item:?}: {text}");
        }
    };
    let once = |item: &Item, all: &[&str]| {
        once_at(WIDE, item, all);
        once_at(WIDEST, item, all);
    };
    once(&Item::Run(150), &["cargo test exited 101", "ops"]);
    once(&Item::Run(152), &["GET /orders.csv", "12 min"]);
    // Where its line cuts the title the detail has it whole.
    once_at(WIDEST, &Item::Run(152), &["#61 Export endpoint"]);
    once(&Item::Run(153), &["The commit is fine", "reviewer"]);
    let nightly = Item::Routine("nightly-e2e".into());
    once(&nightly, &["qa", "tomorrow"]);
    once(&Item::Page(Part::Routines), &["after failing", "tomorrow"]);
    once(&Item::Page(Part::Connections), &["needs connecting"]);
    once(&Item::Usage, &["switched itself off", "of 2M a day"]);
    let runs = drawn(&on(&Item::Page(Part::Runs), WIDE));
    assert!(!runs.contains("run #15"), "they're all listed: {runs}");
}

/// Two runs of a bot whose lines read the same say which each is; the others
/// don't.
#[test]
fn lines_that_read_the_same_say_their_run() {
    let text = drawn(&page(NARROW));
    assert!(!text.contains("run #149"), "{text}");
    let mut app = page(NARROW);
    let mut runs = app.runs.clone();
    let mut twin = runs.last().expect("the developer's").clone();
    twin.number = 148;
    runs.push(twin);
    app.update(Msg::Runs(runs));
    let text = flat(&drawn(&app));
    for said in ["run #149 · Hi! Two tests", "run #148 · Hi! Two tests"] {
        assert!(text.contains(said), "{said}: {text}");
    }
    assert!(!text.contains("run #153"), "reviewer's: {text}");
}

/// In a window that shows the detail beside the list, a line keeps what its
/// run is for and what came of it.
#[test]
fn a_line_beside_the_detail_keeps_its_words() {
    for size in [(150, 40), WIDE] {
        let mut app = page(size);
        assert!(crate::tui::view::beside(&app));
        let mut runs = app.runs.clone();
        let sentence = "The commit does all the card asks.";
        for run in &mut runs {
            run.tainted = run.number == 151;
            run.said = Some(sentence.into());
        }
        app.update(Msg::Runs(runs));
        let text = drawn(&app);
        let page: Vec<_> = text.lines().map(beside).collect();
        let said = |words: &str| page.iter().any(|line| flat(line).contains(words));
        assert!(said("designer #62 Export button"), "{text}");
        assert!(said("asks you · ! tainted"), "{text}");
        assert!(said(&format!("reviewer 11:59 {sentence}")), "{text}");
    }
}
