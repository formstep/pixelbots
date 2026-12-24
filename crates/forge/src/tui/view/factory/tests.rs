//! The factory page as drawn: a factory with something in every part of
//! its list, what's picked in full beside it, and what stands where there's
//! nothing.

use crate::tui::app::{App, Msg, Part};
use crate::tui::factory::Item;
use crate::tui::keys::tests::run;
use crate::tui::routines::RoutinesMsg;
use crate::tui::secrets::SecretsMsg;
use crate::tui::view::tests::{bot, flat, screen};
use crate::tui::view::{Theme, tests::buffer};
use forge_proto::{
    BotStatus, FireOutcome, FiredRun, McpConnect, McpServerInfo, RoutineAction, RoutineFire,
    RoutineInfo, RoutineList, RoutineSwitch, RunStatus, TriggerKind, UsageSummary, Used, UsedBy,
    UsedInDay, UsedOnCard,
};

const HOUR: i64 = 3_600_000;

fn started(run: u64, at_ms: i64) -> RoutineFire {
    RoutineFire {
        event: "commit 4db8966".into(),
        outcome: FireOutcome::Started,
        run: Some(FiredRun {
            number: run,
            status: RunStatus::Completed,
        }),
        workflow_run: None,
        fired_at_ms: at_ms,
    }
}

fn routine(name: &str, on: TriggerKind, when: &str, bot: &str) -> RoutineInfo {
    RoutineInfo {
        name: name.into(),
        on,
        when: when.into(),
        project: Some("shop".into()),
        action: RoutineAction::Bot { bot: bot.into() },
        channel: None,
        instruction: "Review the diff against the coding standards and the card's spec.".into(),
        guards: vec!["once for each commit".into()],
        switch: RoutineSwitch::On,
        last: None,
        next_ms: None,
    }
}

fn routines(now: i64) -> RoutineList {
    let mut review = routine(
        "review-on-commit",
        TriggerKind::Commit,
        "on a commit to main",
        "reviewer",
    );
    review.last = Some(started(153, now));
    let mut nightly = routine(
        "nightly-e2e",
        TriggerKind::Schedule,
        "every night at 02:00",
        "qa",
    );
    nightly.next_ms = Some(now + 26 * HOUR);
    let mut off = routine(
        "board-summary",
        TriggerKind::Schedule,
        "weekdays at 17:45",
        "lead",
    );
    off.switch = RoutineSwitch::Off;
    let mut failing = routine(
        "heal-incident",
        TriggerKind::ErrorSource,
        "on a Sentry error",
        "ops",
    );
    failing.switch = RoutineSwitch::Tripped;
    RoutineList {
        host: Some("erik-mbp".into()),
        here: true,
        this_mac: Some("erik-mbp".into()),
        paused_at_ms: None,
        routines: vec![review, nightly, off, failing],
    }
}

fn server(id: &str, connected: bool) -> McpServerInfo {
    McpServerInfo {
        id: id.into(),
        reach: format!("https://mcp.{id}.com/mcp"),
        instances: "shared".into(),
        running: connected,
        tools: connected.then_some(12),
        last_error: None,
        connect: McpConnect::SignIn,
        connected,
    }
}

pub(in crate::tui) fn usage() -> UsageSummary {
    let used = |tokens, runs| Used { tokens, runs };
    let by = |name: Option<&str>, tokens, runs| UsedBy {
        name: name.map(String::from),
        used: used(tokens, runs),
    };
    let card = |card, title: Option<&str>, tokens| UsedOnCard {
        card,
        title: title.map(String::from),
        used: used(tokens, 1),
    };
    // A Monday, a Tuesday and a Wednesday, at noon wherever this runs.
    let day = |n: i64| 1_797_854_400_000 + n * 24 * HOUR;
    let on = |n, tokens| UsedInDay {
        from_ms: day(n),
        used: used(tokens, 9),
    };
    UsageSummary {
        daily_tokens: 2_000_000,
        today: used(412_000, 36),
        by_bot: vec![
            by(Some("developer"), 238_000, 14),
            by(Some("designer"), 121_000, 9),
            by(Some("reviewer"), 41_000, 12),
            by(Some("qa"), 12_000, 1),
        ],
        by_start: vec![
            by(None, 359_000, 23),
            by(Some("review-on-commit"), 41_000, 12),
            by(Some("nightly-e2e"), 12_000, 1),
        ],
        by_card: vec![
            card(Some(61), Some("Export endpoint GET /orders.csv"), 164_000),
            card(Some(62), Some("Export button on the orders page"), 58_000),
            card(None, None, 190_000),
        ],
        week: vec![on(0, 1_300_000), on(1, 1_200_000), on(2, 412_000)],
        failed: 2,
        asks: 3,
        answered_in_ms: Some(240_000),
    }
}

/// A factory at work, the keys in its page's list.
pub(in crate::tui) fn acme() -> App {
    let now = jiff::Timestamp::now().as_millisecond();
    let mut app = crate::tui::view::tests::app();
    let mut lead = bot("lead", BotStatus::Idle, None);
    lead.description = "Plans the work and hands it on.".into();
    let mut developer = bot("developer", BotStatus::Running, Some(152));
    developer.description = "Writes the code and its tests, in a branch of its own.".into();
    let mut qa = bot("qa", BotStatus::Idle, None);
    qa.notes = 2;
    app.update(Msg::Bots(vec![
        lead,
        developer,
        bot("designer", BotStatus::Waiting, Some(151)),
        bot("reviewer", BotStatus::Idle, None),
        qa,
        bot("ops", BotStatus::Idle, None),
    ]));
    let of = |number, by: &str, status, card| {
        let mut run = run(number, "all", status);
        run.bot = by.into();
        run.card = card;
        run.created_at_ms = now;
        run
    };
    app.update(Msg::Runs(vec![
        of(153, "reviewer", RunStatus::Completed, None),
        of(152, "developer", RunStatus::Running, Some(61)),
        of(151, "designer", RunStatus::Waiting, Some(62)),
        of(150, "ops", RunStatus::Failed, None),
        of(149, "developer", RunStatus::Completed, None),
    ]));
    app.open_part(Part::Overview);
    app.update(Msg::Routines(RoutinesMsg::Listed(routines(now))));
    app.update(Msg::Secrets(SecretsMsg::Listed(
        Vec::new(),
        vec![server("github", true), server("sentry", false)],
    )));
    app.update(Msg::Usage(Ok(usage())));
    app
}

/// [`acme`] in a terminal `size` big, with `item` picked.
pub(in crate::tui) fn on(item: &Item, (width, height): (u16, u16)) -> App {
    let mut app = acme();
    app.update(Msg::Resized { width, height });
    app.pick_item_of_factory(item.clone());
    if let Item::Routine(name) = item {
        let now = jiff::Timestamp::now().as_millisecond();
        let fires = vec![started(153, now), started(149, now)];
        let happened = RoutinesMsg::Happened(name.clone(), fires);
        app.update(Msg::Routines(happened));
    }
    assert_eq!(app.factory_item(), *item, "it's listed");
    app
}

const WIDE: (u16, u16) = (164, 44);
const NARROW: (u16, u16) = (80, 40);

fn bot_named(id: &str) -> Item {
    Item::Bot(id.into())
}

/// The page with `item` picked, and in its detail's place if it's narrow.
fn detail(item: &Item, size: (u16, u16)) -> String {
    let mut app = on(item, size);
    app.factory.open = true;
    screen(&app, size.0, size.1)
}

fn says(text: &str, all: &[&str]) {
    let flat = flat(text);
    for said in all {
        assert!(flat.contains(said), "{said}: {text}");
    }
}

#[test]
fn the_list_has_the_whole_factory_each_with_what_it_is_doing() {
    let app = on(&bot_named("lead"), NARROW);
    let text = screen(&app, NARROW.0, NARROW.1);
    let rows: Vec<String> = text
        .lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect();
    let mut from = 0;
    for said in [
        "bots",
        "developer working",
        "designer asking you",
        "qa 2 notes",
        "ops × run #150 failed",
        "routines",
        "review-on-commit on a commit to main",
        "× heal-incident on a Sentry error off after failing",
        "nightly-e2e every night at 02:00",
        "board-summary weekdays at 17:45 off",
        "history",
        "runs newest #153 reviewer · ✓ completed",
        "log everything that happened",
        "connections",
        "github running",
        "sentry ! needs connecting on this Mac",
        "usage",
        "today 412k of 2M tokens",
        "2.9M this week",
    ] {
        let at = rows[from..].iter().position(|row| row.contains(said));
        from += at.unwrap_or_else(|| panic!("no {said:?} after row {from}: {text}")) + 1;
    }
}

/// Where the detail stands beside the list it leaves how a routine is now to
/// its line, so that's whole there whatever the routine is called.
#[test]
fn how_a_routine_is_now_is_said_beside_its_detail_however_long_its_name() {
    let long = "review-every-commit-of-the-shop-on-main";
    let mut app = on(&Item::Routine("nightly-e2e".into()), WIDE);
    let mut list = app.routines.list.clone().expect("listed");
    for routine in &mut list.routines {
        routine.name = format!("{}-{long}", routine.name);
        routine.when = "on a commit to main of the shop or of its web client".into();
    }
    app.update(Msg::Routines(RoutinesMsg::Listed(list)));
    let states = [
        ("review-on-commit", " on "),
        ("heal-incident", " off after failing "),
        ("nightly-e2e", " next tomorrow "),
        ("board-summary", " off "),
    ];
    for width in 100..=130 {
        app.update(Msg::Resized { width, height: 40 });
        for (name, state) in states {
            app.pick_item_of_factory(Item::Routine(format!("{name}-{long}")));
            let text = screen(&app, width, 40);
            let line = text.lines().find(|line| line.starts_with(" ›"));
            let line = line.unwrap_or_else(|| panic!("{name} is picked: {text}"));
            let list = line.split('│').next().unwrap_or_default().to_owned() + " ";
            assert!(list.contains(state), "{state} at {width}: {text}");
        }
    }
}

/// Usage opened in the list's place says what the day took once, whichever
/// of its rows the window has.
#[test]
fn the_days_total_goes_on_top_only_where_its_own_row_is_cut() {
    let mut app = on(&Item::Usage, NARROW);
    app.factory.open = true;
    let mut on_top = 0;
    for (width, height) in [60, 80, 100].iter().flat_map(|w| (20..50).map(|h| (*w, h))) {
        app.update(Msg::Resized { width, height });
        let text = screen(&app, width, height);
        let today = |line: &str| line.trim().starts_with("today") && line.contains("412k");
        let total = text.contains("412k of 2M tokens");
        assert_ne!(total, text.lines().any(today), "{width}×{height}: {text}");
        on_top += usize::from(total);
    }
    assert!(on_top > 0, "it's cut in none of them");
}

/// The parts of the list have their names alone, and its lines say the rest.
/// The factory's own name stands over it only where the header can't say it.
#[test]
fn the_list_sums_nothing_up_and_names_the_factory_if_the_header_cant() {
    let app = on(&bot_named("lead"), NARROW);
    let named = |width| {
        let text = screen(&app, width, 40);
        let mut lines = text.lines().map(str::trim);
        for part in ["bots", "routines", "history", "connections", "usage"] {
            assert!(lines.any(|line| line == part), "{part}: {text}");
        }
        let header = text.lines().next().expect("a header").contains("acme");
        (header, text.lines().any(|line| line.trim() == "acme"))
    };
    assert_eq!(named(62), (false, true));
    assert_eq!(named(80), (true, false));
}

/// What the day used in all is said where the table that ends in it is cut,
/// and only if the list isn't there to say it.
#[test]
fn the_days_total_is_said_once_however_small_the_terminal() {
    let total = "412k of 2M tokens";
    for (size, times) in [(NARROW, 0), ((80, 24), 1), ((60, 20), 1), (WIDE, 1)] {
        let mut app = on(&Item::Usage, size);
        app.factory.open = size != WIDE;
        let text = screen(&app, size.0, size.1);
        assert_eq!(text.matches(total).count(), times, "{size:?}: {text}");
        assert!(times > 0 || text.contains("of 2M a day"), "{text}");
    }
}

/// What a bot's day took, what starts it, and its runs, the newest of
/// which says what it does now.
#[test]
fn a_picked_bot_shows_its_work_and_its_newest_runs() {
    for size in [WIDE, NARROW] {
        let text = detail(&bot_named("developer"), size);
        says(
            &text,
            &[
                "Writes the code and its tests, in a branch of its own.",
                "recent",
                "run #152 running · #61 Export endpoint",
                "run #149 completed",
            ],
        );
        if size == NARROW {
            assert!(!text.contains("run #150"), "ops's: {text}");
        }
        assert!(!text.contains("238k"), "usage says it of each: {text}");
        let starts = detail(&bot_named("reviewer"), size);
        says(&starts, &["routines review-on-commit"]);
        let switched = flat(&starts).contains("review-on-commit (on)");
        assert_eq!(switched, size == NARROW, "else its own line says it");
        says(&detail(&bot_named("lead"), size), &["nothing yet"]);
        let notes = flat(&detail(&bot_named("qa"), size));
        let beside = "its line in the list says how many wait";
        assert_eq!(
            notes.contains("notes 2 waiting"),
            size == NARROW,
            "{beside}"
        );
    }
}

/// Where a list is too narrow for all of it, what starts a routine stays
/// whole and when it last started goes: that it's on is always said.
#[test]
fn a_routine_that_has_run_is_still_said_to_be_on() {
    let mut app = on(&bot_named("lead"), NARROW);
    let mut list = app.routines.list.clone().expect("listed");
    list.routines.retain(|a| a.on != TriggerKind::Schedule);
    list.routines[1].switch = RoutineSwitch::Off;
    list.routines[0].when = "on a card moved, into ready".into();
    app.update(Msg::Routines(RoutinesMsg::Listed(list)));
    for (width, shown) in [
        (80, "on a card moved, into ready  on · last "),
        (62, "on a card moved, into ready  on "),
        (120, "on a card moved, into ready  on "),
    ] {
        app.update(Msg::Resized { width, height: 40 });
        let text = screen(&app, width, 40);
        let row = text.lines().find(|row| row.contains("review-on-commit"));
        let row = format!("{} ", row.unwrap_or_default());
        assert!(row.contains(shown), "{width}: {text}");
    }
}

/// While they're all paused, one that's on isn't said to be on or due, on
/// its line, in its detail, in its bot's, or where they're counted.
#[test]
fn a_paused_routine_isnt_said_to_be_on() {
    let mut app = on(&Item::Routine("nightly-e2e".into()), WIDE);
    // As it's drawn: the list and the detail stand side by side.
    let shows = |app: &App, all: &[&str]| {
        let text = screen(app, WIDE.0, WIDE.1);
        for said in all {
            assert!(text.contains(said), "{said}: {text}");
        }
        text
    };
    shows(&app, &["on · last", "next "]);
    let mut list = app.routines.list.clone().expect("listed");
    list.paused_at_ms = Some(5);
    app.update(Msg::Routines(RoutinesMsg::Listed(list)));
    let paused = ["every night at 02:00  paused", "off after failing"];
    let text = shows(&app, &paused);
    for gone in ["on · last", "next "] {
        assert!(!text.contains(gone), "{gone}: {text}");
    }
    app.pick_item_of_factory(bot_named("reviewer"));
    let text = shows(&app, &["│   routines review-on-commit"]);
    assert!(!text.contains("(paused)"), "its own line says it: {text}");
    let opened = &["routines review-on-commit (paused)"];
    app.factory.open = true;
    says(&screen(&app, NARROW.0, NARROW.1), opened);
}

/// A server that's set up and that nothing uses now isn't running.
#[test]
fn a_connection_that_waits_to_be_used_is_ready() {
    let mut app = on(&Item::Connection("github".into()), WIDE);
    let mut idle = server("github", true);
    idle.running = false;
    app.update(Msg::Secrets(SecretsMsg::Listed(Vec::new(), vec![idle])));
    let text = screen(&app, WIDE.0, WIDE.1);
    says(&text, &["shared by all runs, started when one needs it"]);
    let line = text.lines().find(|row| row.contains("›     github"));
    assert!(line.is_some_and(|row| row.contains(" ready ")), "{text}");
    assert_eq!(text.matches("ready").count(), 1, "{text}");
}

#[test]
fn a_picked_connection_says_what_it_offers_and_how_to_connect_it() {
    for size in [WIDE, NARROW] {
        let there = detail(&Item::Connection("github".into()), size);
        says(
            &there,
            &[
                "reach https://mcp.github.com/mcp",
                "offers 12 tools",
                "shared by all runs",
            ],
        );
        assert!(!there.contains("/connect"), "{there}");
        let now = there.contains("running now");
        assert_eq!(now, size == NARROW, "else its line says it: {there}");
        says(
            &detail(&Item::Connection("sentry".into()), size),
            &["not listed yet", "Connect it with /connect sentry"],
        );
    }
}

/// The day by who, by what started it, by card and against its budget; and
/// how often it needed you.
#[test]
fn what_the_day_used_is_told_apart() {
    for size in [WIDE, NARROW] {
        says(
            &detail(&Item::Usage, size),
            &[
                "Usage today",
                "developer 238k 58% 14",
                "you, in a chat or on a card 359k 87% 23",
                "review-on-commit 41k 10% 12",
                "#61 Export endpoint GET /orders.csv 164k 40%",
                "no card 190k 46%",
                "this week tokens of 2M a day",
                "needed you 3 asks today, answered in 4 min on average",
                "went wrong 2 runs failed · 1 routine switched itself off",
            ],
        );
        let today = flat(&detail(&Item::Usage, size)).contains("today 412k 21%");
        assert_eq!(today, size == NARROW, "else the list's line says it");
    }
}

#[test]
fn a_used_up_budget_and_an_unread_one_say_so() {
    let mut app = on(&Item::Usage, WIDE);
    let mut all = usage();
    all.today.tokens = all.daily_tokens;
    app.update(Msg::Usage(Ok(all)));
    let used_up = "Routines start nothing more today: the budget is used.";
    says(&screen(&app, WIDE.0, WIDE.1), &[used_up]);

    app.update(Msg::Usage(Err("forged is older than this".into())));
    let text = screen(&app, WIDE.0, WIDE.1);
    says(&text, &["× can't be read: forged is older than this"]);
    assert!(!text.contains(used_up), "{text}");
}

/// A bot, a card or a server may be called anything: none of it is an
/// escape the terminal acts on.
#[test]
fn what_others_named_is_drawn_clean() {
    let mut app = on(&Item::Usage, WIDE);
    let mut all = usage();
    all.by_card[0].title = Some("a\u{1b}[2Jcard".into());
    all.by_start[1].name = Some("start\u{1b}[2Jed".into());
    app.update(Msg::Usage(Ok(all)));
    let mut sentry = server("sen\u{1b}[2Jtry", true);
    sentry.last_error = Some("no\u{1b}[2Jpe".into());
    let servers = SecretsMsg::Listed(Vec::new(), vec![sentry.clone()]);
    app.update(Msg::Secrets(servers));
    for item in [Item::Usage, Item::Connection(sentry.id)] {
        app.pick_item_of_factory(item);
        let text = screen(&app, WIDE.0, WIDE.1);
        assert!(!text.contains('\u{1b}') && !text.contains("[2J"), "{text}");
    }
}

/// In a small terminal the list's end is out of view: its last row says how
/// much more there is, and a click there goes on to it.
#[test]
fn a_list_taller_than_its_pane_counts_the_rest() {
    use crate::tui::mouse::tests::click_on;
    let mut app = on(&Item::Bot("lead".into()), (80, 24));
    let text = screen(&app, 80, 24);
    says(&text, &["↓ 2 more"]);
    assert!(!text.contains("sentry"), "{text}");
    for _ in 0..12 {
        // Not the footer's `↑/↓`.
        let shown = screen(&app, 80, 24);
        let below = |row: &str| row.contains("↓ ") && row.ends_with(" more");
        if !shown.lines().any(below) {
            break;
        }
        click_on(&mut app, " more");
    }
    let text = screen(&app, 80, 24);
    says(&text, &["sentry", "today", "↑ "]);
    let roomy = screen(&app, WIDE.0, WIDE.1);
    assert!(!roomy.contains(" more"), "{roomy}");
}

/// A new factory has a word on what goes where, and no empty connections.
#[test]
fn an_empty_factory_says_what_goes_where() {
    let mut app = crate::tui::view::tests::app();
    app.update(Msg::Bots(Vec::new()));
    app.open_part(Part::Overview);
    let text = screen(&app, 80, 24);
    says(&text, &["Loading the routines…", "today loading…"]);
    let mut none = routines(0);
    none.routines.clear();
    app.update(Msg::Routines(RoutinesMsg::Listed(none)));
    let text = screen(&app, 80, 24);
    says(
        &text,
        &[
            "No bots yet. Each is a folder in the factory's bots/.",
            "No routines yet.",
            "runs none yet",
        ],
    );
    assert!(!text.contains("connections"), "{text}");
}

#[test]
fn the_page_is_drawn_in_a_window_of_a_few_cells() {
    let items = acme().factory_items();
    for item in items {
        let mut app = on(&item, WIDE);
        for open in [false, true] {
            app.factory.open = open;
            for width in (1..24).chain([60, 110, 111]) {
                for height in 1..14 {
                    buffer(&app, &Theme::plain(), width, height);
                }
            }
        }
    }
}
