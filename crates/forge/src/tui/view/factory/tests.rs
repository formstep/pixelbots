//! The factory page as drawn: a factory with something in every part of it,
//! the lists of all it has with what's picked in full, and what stands where
//! there's nothing. What goes on in it is `overview`'s, a run is `run`'s.

use crate::tui::app::{App, Msg, Part};
use crate::tui::factory::Item;
use crate::tui::keys::tests::run;
use crate::tui::routines::RoutinesMsg;
use crate::tui::secrets::SecretsMsg;
use crate::tui::view::tests::{beside, bot, flat, screen};
use crate::tui::view::{Theme, tests::buffer};
use forge_proto::{
    ApprovalInfo, ApprovalStatus, Ask, BotStatus, FireOutcome, FiredRun, LimitsRead, McpConnect,
    McpServerInfo, McpToolsAsk, ProviderLimits, RoutineAction, RoutineFire, RoutineInfo,
    RoutineList, RoutineSwitch, RunStatus, RunSummary, TriggerKind, UsageLimit, UsageLimits,
    UsageSummary, Used, UsedInDay,
};
use jiff::ToSpan;
use jiff::civil::{Date, DateTime};

const HOUR: i64 = 3_600_000;

/// What came of a commit: `run` started at `at_ms`, which is done.
pub(in crate::tui) fn started(run: u64, at_ms: i64) -> RoutineFire {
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
    // Tomorrow whatever the hour: `now` + 26 hours is two days ahead from
    // 22:00 on.
    nightly.next_ms = Some(noon() + 24 * HOUR);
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

/// Today at noon wherever this runs, so that an hour more or less is the
/// same day.
pub(in crate::tui) fn noon() -> i64 {
    local(jiff::Zoned::now().date().at(12, 0, 0, 0))
}

/// A time on this Mac's clock.
pub(in crate::tui) fn local(at: DateTime) -> i64 {
    let zoned = at.to_zoned(jiff::tz::TimeZone::system());
    zoned.expect("a time there").timestamp().as_millisecond()
}

/// Claude's limits as designer drew them, read on `today` at `at_ms`: one
/// resets tomorrow and two on the fourth day from today.
pub(in crate::tui) fn limits(today: Date, at_ms: i64) -> UsageLimits {
    let limit = |name: &str, percent, days: i64, hour| {
        let day = today.checked_add(days.days()).expect("a day");
        UsageLimit {
            name: name.into(),
            percent,
            resets_at_ms: Some(local(day.at(hour, 0, 0, 0))),
        }
    };
    UsageLimits {
        providers: vec![ProviderLimits {
            name: "Claude".into(),
            read: Some(LimitsRead {
                at_ms,
                limits: vec![
                    limit("session", 47, 1, 1),
                    limit("week", 49, 4, 10),
                    limit("week, Fable", 41, 4, 10),
                ],
            }),
            unread: None,
        }],
    }
}

pub(in crate::tui) fn usage() -> UsageSummary {
    let used = |tokens, runs| Used { tokens, runs };
    // Three days, the last one today.
    let on = |n: i64, tokens| UsedInDay {
        from_ms: noon() - (2 - n) * 24 * HOUR,
        used: used(tokens, 9),
    };
    UsageSummary {
        daily_tokens: 2_000_000,
        today: used(412_000, 36),
        week: vec![on(0, 1_300_000), on(1, 1_200_000), on(2, 412_000)],
        failed: 2,
        asks: 3,
        answered_in_ms: Some(240_000),
    }
}

/// What the bots of [`acme`] did today: one run went wrong, one is under
/// way, one asks and two are done.
fn day_of_work(now: i64) -> Vec<RunSummary> {
    const MIN: i64 = 60_000;
    let of = |number, by: &str, status, ended: i64| {
        let mut run = run(number, "all", status);
        run.bot = by.into();
        run.created_at_ms = now - ended - 12 * MIN;
        run.updated_at_ms = now - ended;
        run
    };
    vec![
        RunSummary {
            routine: Some("review-on-commit".into()),
            said: Some(REVIEWED.into()),
            ..of(153, "reviewer", RunStatus::Completed, MIN)
        },
        RunSummary {
            card: Some(61),
            card_title: Some("Export endpoint GET /orders.csv".into()),
            asked: Some("@developer build it".into()),
            ..of(152, "developer", RunStatus::Running, 0)
        },
        RunSummary {
            card: Some(62),
            card_title: Some("Export button on the orders page".into()),
            ..of(151, "designer", RunStatus::Waiting, 0)
        },
        RunSummary {
            asked: Some("@ops put the docs online".into()),
            error: Some("cargo test exited 101".into()),
            ..of(150, "ops", RunStatus::Failed, 2 * MIN)
        },
        RunSummary {
            asked: Some("@developer why is the test red?".into()),
            said: Some("Hi! Two tests were wrong. Both are fixed.".into()),
            ..of(149, "developer", RunStatus::Completed, 3 * MIN)
        },
    ]
}

/// What the newest run came to, as its bot wrote it.
pub(super) const REVIEWED: &str = "The commit is **fine** as it is.\n\n- `core.rs` has a test now.";

/// A factory at work at noon, the keys in its page's first list.
pub(in crate::tui) fn acme() -> App {
    let now = noon();
    let mut app = crate::tui::view::tests::app();
    app.now_ms = now;
    app.update(Msg::Bots(vec![
        bot("lead", BotStatus::Idle, None),
        bot("developer", BotStatus::Running, Some(152)),
        bot("designer", BotStatus::Waiting, Some(151)),
        bot("reviewer", BotStatus::Idle, None),
        bot("qa", BotStatus::Idle, None),
        bot("ops", BotStatus::Idle, None),
    ]));
    app.update(Msg::Runs(day_of_work(now)));
    app.open_part(Part::Overview);
    app.update(Msg::Routines(RoutinesMsg::Listed(routines(now))));
    app.update(Msg::Secrets(SecretsMsg::Listed(
        Vec::new(),
        vec![server("github", true), server("sentry", false)],
    )));
    app.update(Msg::Usage(Ok(usage())));
    app.update(Msg::Limits(Ok(limits(jiff::Zoned::now().date(), now))));
    app.update(crate::tui::after_limit::tests::goes_on());
    app
}

/// [`acme`] in a terminal `size` big, with `item` picked, in the list that
/// has it; what was used has a view of its own.
pub(in crate::tui) fn on(item: &Item, (width, height): (u16, u16)) -> App {
    let mut app = acme();
    app.update(Msg::Resized { width, height });
    if *item == Item::Usage {
        app.open_part(Part::Used);
    }
    app.pick_item_of_factory(item.clone());
    if let Item::Routine(name) = item {
        let now = app.now_ms;
        let fires = vec![started(153, now), started(149, now)];
        let happened = RoutinesMsg::Happened(name.clone(), fires);
        app.update(Msg::Routines(happened));
    }
    assert_eq!(app.factory_item().as_ref(), Some(item), "it's listed");
    app
}

/// Beside the sidebar the page has 134 columns.
pub(super) const WIDE: (u16, u16) = (164, 44);
/// And here 164, with room in the list for what the detail beside it says.
pub(super) const WIDEST: (u16, u16) = (194, 44);
pub(super) const NARROW: (u16, u16) = (80, 40);

/// The page with `item` picked, and in its detail's place if it's narrow.
pub(super) fn detail(item: &Item, size: (u16, u16)) -> String {
    let mut app = on(item, size);
    app.factory.open = true;
    screen(&app, size.0, size.1)
}

pub(super) fn says(text: &str, all: &[&str]) {
    let flat = flat(text);
    for said in all {
        assert!(flat.contains(said), "{said}: {text}");
    }
}

/// All there is of each is on a page of its own, under the way back.
#[test]
fn each_list_has_all_there_are_with_what_each_is_doing() {
    for (part, lines) in [
        (
            Part::Routines,
            vec![
                "activity · routines",
                "review-on-commit on a commit to main on",
                "× heal-incident on a Sentry error off after failing",
                "nightly-e2e every night at 02:00 next",
                "board-summary weekdays at 17:45 off",
            ],
        ),
        (
            Part::Connections,
            vec![
                "activity · connections",
                "github running",
                "! sentry needs connecting on this Mac",
            ],
        ),
    ] {
        for size in [NARROW, WIDE, WIDEST] {
            let text = listed(part, size);
            if (part, size) == (Part::Routines, WIDE) {
                // What starts each is in the detail beside them.
                let lines = [
                    "activity · routines",
                    "review-on-commit on",
                    "× heal-incident off after failing",
                    "nightly-e2e next tomorrow",
                    "board-summary off",
                ];
                in_order(&text, &lines);
            } else {
                in_order(&text, &lines);
            }
        }
    }
}

/// The list `part` of [`acme`] in a terminal `size` big.
fn listed(part: Part, (width, height): (u16, u16)) -> String {
    let mut app = acme();
    app.update(Msg::Resized { width, height });
    app.open_part(part);
    screen(&app, width, height)
}

/// Each of `all` stands on a row of `text` under the one before it.
pub(super) fn in_order(text: &str, all: &[&str]) {
    let rows: Vec<String> = text
        .lines()
        .map(|l| beside(l).split_whitespace().collect::<Vec<_>>().join(" "))
        .collect();
    let mut from = 0;
    for said in all {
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
            let mut lines = text.lines().map(beside);
            let line = lines.find(|line| line.starts_with(" ›"));
            let line = line.unwrap_or_else(|| panic!("{name} is picked: {text}"));
            let list = line.split('│').next().unwrap_or_default().to_owned() + " ";
            assert!(list.contains(state), "{state} at {width}: {text}");
        }
    }
}

/// [`usage`] in a week that's `days` long until now.
pub(in crate::tui) fn a_week_of(days: usize) -> UsageSummary {
    let mut all = usage();
    let today = all.week.pop().expect("today");
    let ago = (0..).map(|n| UsedInDay {
        from_ms: today.from_ms - n * 24 * HOUR,
        ..today
    });
    all.week = ago.take(days).collect();
    all.week.reverse();
    all
}

/// A full week stands whole in the usual window, with what came of today.
#[test]
fn a_full_week_fits_in_80_by_24() {
    let mut app = on(&Item::Usage, (80, 24));
    app.update(Msg::Usage(Ok(a_week_of(7))));
    let text = screen(&app, 80, 24);
    in_order(&text, &["Your limits", "today 412k 21%", "went wrong"]);
    assert!(!text.contains("more lines"), "{text}");
}

/// A week with only today has a table of one row, and what that means under
/// it, at every size.
#[test]
fn a_mondays_table_has_todays_row() {
    /// The rows from Claude's last limit to `needed you`.
    fn between(app: &App, (width, height): (u16, u16)) -> Vec<String> {
        let text = screen(app, width, height);
        let rows = text.lines().map(|l| flat(l).trim().to_owned());
        rows.skip_while(|l| !l.starts_with("week, Fable"))
            .skip(1)
            .take_while(|l| !l.starts_with("needed you"))
            .collect()
    }
    const HEAD: &str = "Used in this factory tokens of 2M a day";
    const USED_UP: &str = "Routines start nothing more today: the budget is used.";
    let monday = a_week_of(1);
    let mut spent = a_week_of(1);
    spent.today.tokens = spent.daily_tokens;
    spent.week[0].used = spent.today;
    let cases: [(_, &[&str]); 2] = [
        (&monday, &["", HEAD, "today 412k 21%", ""]),
        (&spent, &["", HEAD, "today 2M 100%", USED_UP, ""]),
    ];
    for size in [WIDE, NARROW] {
        for (usage, rows) in cases {
            let mut app = on(&Item::Usage, size);
            app.update(Msg::Usage(Ok(usage.clone())));
            assert_eq!(between(&app, size), rows, "{size:?}");
        }
    }
}

/// While they're all paused, one that's on isn't said to be on or due, on
/// its line or in its detail.
#[test]
fn a_paused_routine_isnt_said_to_be_on() {
    // As it's drawn: the list and the detail stand side by side.
    let shows = |app: &App, all: &[&str]| {
        let text = screen(app, app.panes.width, app.panes.height);
        for said in all {
            assert!(text.contains(said), "{said}: {text}");
        }
        text
    };
    for (size, is_on, paused) in [
        (
            WIDEST,
            "on a commit to main   on ",
            "every night at 02:00  paused",
        ),
        (WIDE, "review-on-commit  on ", "nightly-e2e       paused"),
    ] {
        let mut app = on(&Item::Routine("nightly-e2e".into()), size);
        app.open_part(Part::Routines);
        shows(&app, &[is_on, "next "]);
        let mut list = app.routines.list.clone().expect("listed");
        list.paused_at_ms = Some(5);
        app.update(Msg::Routines(RoutinesMsg::Listed(list)));
        let text = shows(&app, &[paused, "off after failing"]);
        for gone in [is_on, "next "] {
            assert!(!text.contains(gone), "{gone}: {text}");
        }
    }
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
            &[
                "tools listed once it starts",
                "Connect it with /connect sentry",
            ],
        );
    }
}

/// The week by day against the day's budget, how often today needed you and
/// what went wrong.
#[test]
fn usage_says_the_week_by_day_and_what_today_came_to() {
    for size in [WIDE, NARROW] {
        let app = on(&Item::Usage, size);
        let text = screen(&app, size.0, size.1);
        says(
            &text,
            &[
                "Used in this factory tokens of 2M a day",
                "1.3M 65%",
                "1.2M 60%",
                "today 412k 21%",
                "needed you 3 asks today, answered in 4 min on average",
                "went wrong 2 runs failed · 1 routine switched itself off",
            ],
        );
    }
}

/// The table's title is whole in the narrowest page, and in the narrowest
/// one beside the sidebar.
#[test]
fn the_weeks_title_is_whole_at_every_width() {
    for width in (60..70).chain(110..130) {
        let text = screen(&on(&Item::Usage, (width, 40)), width, 40);
        says(&text, &["Used in this factory tokens of 2M a day"]);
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
    let unread = "× can't be read: forged is older than this";
    for (unread, app) in [
        (unread, app),
        ("loading…", {
            let mut app = on(&Item::Usage, WIDE);
            app.factory.usage = None;
            app
        }),
    ] {
        let text = screen(&app, WIDE.0, WIDE.1);
        in_order(&text, &["Used in this factory", unread]);
        for not in [used_up, "a day", "needed you", "went wrong"] {
            assert!(!text.contains(not), "{not}: {text}");
        }
    }
}

/// A bot, a card or a server may be called anything: none of it is an
/// escape the terminal acts on.
#[test]
fn what_others_named_is_drawn_clean() {
    let mut app = on(&Item::Usage, WIDE);
    let mut runs = app.runs.clone();
    for run in &mut runs {
        run.card_title = run.card.map(|_| "a\u{1b}[2Jcard".into());
    }
    app.update(Msg::Runs(runs));
    let mut told = limits(jiff::Zoned::now().date(), noon());
    let claude = &mut told.providers[0];
    claude.name = "Cl\u{1b}[2Jaude".into();
    claude.unread = Some("no\u{1b}[2Jpe".into());
    claude.read.as_mut().expect("read").limits[0].name = "se\u{1b}[2Jssion".into();
    app.update(Msg::Limits(Ok(told)));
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

/// A new factory has a word on what goes where, and no empty groups.
#[test]
fn an_empty_factory_says_what_goes_where() {
    let mut app = crate::tui::view::tests::app();
    app.update(Msg::Bots(Vec::new()));
    app.update(Msg::Resized {
        width: WIDE.0,
        height: WIDE.1,
    });
    app.open_part(Part::Overview);
    let shown = |app: &App| screen(app, WIDE.0, WIDE.1);
    in_order(&shown(&app), &["factory", "routines", "runs", "log"]);
    app.pick_item_of_factory(Item::Page(Part::Routines));
    says(&shown(&app), &["Loading the routines…"]);
    let mut none = routines(0);
    none.routines.clear();
    app.update(Msg::Routines(RoutinesMsg::Listed(none)));
    says(&shown(&app), &["No routines yet."]);
    for part in ["needs a look", "now", "next", "done lately", "connections"] {
        let row = |line: &str| {
            let line = beside(line).trim_start_matches([' ', '›']);
            line.starts_with(part)
        };
        assert!(!shown(&app).lines().any(row), "{part}");
    }
}

/// With a single row for a list, that's the picked line, not where it is.
#[test]
fn the_picked_line_is_the_last_to_go() {
    let mut app = on(&Item::Routine("nightly-e2e".into()), NARROW);
    app.open_part(Part::Routines);
    let nightly = Item::Routine("nightly-e2e".into());
    app.pick_item_of_factory(nightly);
    let rows = |app: &mut App, height| {
        app.update(Msg::Resized { width: 80, height });
        let text = screen(app, 80, height);
        let head = text.contains("activity · routines");
        (head, text.contains("nightly-e2e"))
    };
    let shown: Vec<_> = (5..12).map(|height| rows(&mut app, height)).collect();
    assert!(shown.contains(&(false, true)), "{shown:?}");
    assert!(!shown.contains(&(true, false)), "{shown:?}");
}

#[test]
fn the_page_is_drawn_in_a_window_of_a_few_cells() {
    let items = acme().factory_items().into_iter();
    let server = Item::Connection("github".into());
    for item in items.chain([Item::Usage, server]) {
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

/// `server` asked about before it's ever started, as forged asks it.
fn asked_about(server: &str) -> ApprovalInfo {
    ApprovalInfo {
        id: 12,
        status: ApprovalStatus::Pending,
        run: None,
        requested_by: "forge".into(),
        channel: None,
        ask: Ask::McpTools(McpToolsAsk {
            server: server.into(),
            reach: "gh-mcp".into(),
            settings: Vec::new(),
            known: false,
            tools: Vec::new(),
        }),
        answer: None,
        said: None,
        created_at_ms: 0,
    }
}

/// A connection bots can't use until you allow it doesn't say it's ready.
#[test]
fn a_connection_that_waits_for_your_ok_says_so() {
    for size in [WIDE, NARROW] {
        let item = Item::Connection("github".into());
        let mut app = on(&item, size);
        app.open_part(Part::Connections);
        app.update(Msg::Asks(vec![asked_about("github")]));
        let list = screen(&app, size.0, size.1);
        in_order(&list, &["◆ github asks you"]);
        app.factory.open = true;
        let allow = "No bot can use it until you allow it";
        says(&screen(&app, size.0, size.1), &[allow]);
        app.update(Msg::Asks(Vec::new()));
        let answered = screen(&app, size.0, size.1);
        assert!(!answered.contains(allow), "{answered}");
    }
}

/// Servers that need nothing are listed nowhere else: the page says why they
/// can't be read, over what was read before, and never that there are none
/// unless that's known.
#[test]
fn connections_that_cant_be_read_say_why() {
    let why = "× can't be read: forged: refused";
    let none = "No connections yet";
    let unlisted = || Msg::Secrets(SecretsMsg::Unlisted("forged: refused".into()));
    for size in [(60, 20), (80, 24), WIDE] {
        let mut app = acme();
        let (width, height) = size;
        app.update(Msg::Resized { width, height });
        app.secrets = crate::tui::secrets::SecretsPage::default();
        app.open_part(Part::Connections);
        // `flat` leaves out a list that has something beside it.
        let shown = |app: &App| {
            let text = screen(app, width, height);
            format!("{text}\n{}", flat(&text))
        };
        assert!(shown(&app).contains("Loading the connections…"));
        assert!(!shown(&app).contains(none));
        app.update(unlisted());
        assert!(shown(&app).contains(why), "{}", shown(&app));
        assert!(!shown(&app).contains(none) && !shown(&app).contains("Loading"));

        // The first list has the way to it, and beside that it says the same.
        app.open_part(Part::Overview);
        app.pick_item_of_factory(Item::Page(Part::Connections));
        assert_eq!(app.factory_item(), Some(Item::Page(Part::Connections)));
        app.factory.open = true;
        assert!(shown(&app).contains(why), "{}", shown(&app));

        app.open_part(Part::Connections);
        let servers = vec![server("github", true)];
        app.update(Msg::Secrets(SecretsMsg::Listed(Vec::new(), servers)));
        assert!(!shown(&app).contains(why));
        app.update(unlisted());
        in_order(&screen(&app, width, height), &[why, "github running"]);

        app.update(Msg::Secrets(SecretsMsg::Listed(Vec::new(), Vec::new())));
        assert!(shown(&app).contains(none), "{}", shown(&app));
    }
}

/// A run that's over has the time it ended, wherever it's listed.
#[test]
fn a_run_has_one_time_on_every_page() {
    let mut app = on(&Item::Run(149), WIDE);
    let run = app.run_numbered(149).expect("listed");
    let (asked, ended) = (run.created_at_ms, run.updated_at_ms);
    let [asked, ended] = [asked, ended].map(|at| forge::when::near(at, app.now_ms));
    let its = |app: &App| {
        let text = screen(app, WIDE.0, WIDE.1);
        let mut lines = text.lines().map(beside);
        let line = lines.find(|line| line.starts_with(" ›"));
        line.unwrap_or_else(|| panic!("no #149: {text}")).to_owned()
    };
    for part in [Part::Overview, Part::Runs] {
        if part == Part::Runs {
            app.go_to_run(149);
        }
        let line = its(&app);
        assert!(line.contains(&ended), "{ended}: {line}");
        assert!(!line.contains(&asked), "{asked}: {line}");
    }
}
