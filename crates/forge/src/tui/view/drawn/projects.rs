//! The screens for the lead's chat and the projects
//! (docs/design/project-screens.md, parts 2, 3 and 5, with the lead's row
//! and `all` as docs/design/travis-first-screens.md has them, parts 1, 2 and
//! 8): the sidebar with a project, with three and with fifteen, the page of
//! the quiet ones, a project's chat, the board of one and of all, and a new
//! factory, where the lead is alone.

use super::{assert_holds, buffer, rows};
use crate::tui::app::tests::{message, posted};
use crate::tui::app::{App, Focus, Msg, Screen};
use crate::tui::board::BoardMsg;
use crate::tui::board::tests::{card, five, running};
use crate::tui::first_launch::tests as launch;
use crate::tui::keys::asks::tests::{ask, settle};
use crate::tui::keys::tests::{confirm, ctrl, planned, press, run, type_text};
use crate::tui::mouse::tests::click_on;
use crate::tui::projects::tests::{listed, project, shop};
use crate::tui::theme::Theme;
use crate::tui::to_card::Plan;
use crate::tui::view::tests::{app, bot};
use forge_proto::{
    ALL, Actor, BoardInfo, BotInfo, BotStatus, CardColumn, CardInfo, CardRun, LEAD_CHAT,
    PlannedRun, ProjectInfo, RunStatus, RunSummary,
};
use ratatui::crossterm::event::KeyCode;

type State = (&'static str, fn() -> App);

const SMALL: (u16, u16) = (80, 24);
const BIG: (u16, u16) = (120, 40);

const STATES: &[State] = &[
    ("One project, the lead picked", one_project),
    ("The lead works", || {
        let mut app = three();
        app.update(Msg::Runs(vec![leads_run(RunStatus::Running)]));
        app
    }),
    (
        "Something asks in the lead's chat, in a project",
        asks_there,
    ),
    ("The same, in the lead's chat", || {
        let mut app = asks_there();
        app.open(LEAD_CHAT);
        settle(&mut app);
        app
    }),
    ("An `@` in the lead's chat", || {
        let mut app = one_project();
        type_text(&mut app, "@");
        app
    }),
    ("A new factory asks to read your repo", || {
        named(launch::asking())
    }),
    ("A new factory suggests bots", || named(launch::picking())),
    ("A new factory, its form closed", || {
        let mut app = named(launch::asking());
        press(&mut app, KeyCode::Esc);
        app
    }),
    ("A project's chat, one of three", chat),
    ("The same, what it's about whole", || {
        let mut app = chat();
        click_on(&mut app, " more");
        app
    }),
    ("A project's chat, nothing said yet", || {
        let mut app = three();
        app.open("ios-pairing");
        app
    }),
    ("A message that names a card", to_a_card),
    ("After ^c", after_a_stop),
    ("One of fifteen projects", || fifteen("refunds")),
    ("A list cut on both sides", || fifteen("p-7")),
    ("Names of 40 columns, and notes", long_names),
    ("No project", || {
        let mut app = one_project();
        app.update(listed(Vec::new()));
        app
    }),
    ("The projects not loaded", || {
        let mut app = one_project();
        app.projects = crate::tui::projects::Projects::default();
        app
    }),
    ("The quiet ones, on their row", quiet),
    ("The quiet ones, in their list", || {
        let mut app = quiet();
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Down);
        app
    }),
    ("A project's board", || {
        let mut app = three();
        app.open("csv-export");
        on_board(app, "csv-export")
    }),
    ("The board of all", || on_board(three(), ALL)),
    ("The board of the only project", || {
        on_board(one_project(), "shop")
    }),
];

const ABOUT: &str = "Customers can export their orders as CSV, so that their bookkeeping opens \
                     them without work by hand. It begins with one shop's orders of a month, and \
                     an accountant in Oslo and one in Berlin try each version before it's out.";

fn open(count: u32, project: ProjectInfo) -> ProjectInfo {
    ProjectInfo {
        open: count,
        ..project
    }
}

/// Twelve that are quiet, the last used first, a day apart.
fn quiet_ones() -> impl Iterator<Item = ProjectInfo> {
    // 18 December 2026, noon UTC.
    const LAST: i64 = 1_797_595_200_000;
    let names = [
        "csv-import",
        "checkout-retry",
        "new-shop-page",
        "order-search",
        "invoices",
        "a-second-warehouse-for-the-nordic-shops",
        "vat-2026",
        "stock-alerts",
        "faster-start",
        "gift-wrap",
        "dark-emails",
        "first-shop",
    ];
    (0..).zip(names).map(|(day, name)| ProjectInfo {
        quiet: true,
        last_at_ms: LAST - day * 86_400_000,
        about: "Shops bring their orders from another system as a CSV file. Nothing is \
                written until the shop has seen what would change."
            .into(),
        ..project(name, &["developer"])
    })
}

fn on(id: &str, status: BotStatus, card: u64) -> BotInfo {
    BotInfo {
        card: Some(card),
        ..bot(id, status, Some(card))
    }
}

/// Travis, developer as `developer` has it, and three that do nothing.
fn bots(developer: BotInfo) -> Vec<BotInfo> {
    let travis = BotInfo {
        name: "Travis".into(),
        ..bot("lead", BotStatus::Idle, None)
    };
    let idle = ["qa", "reviewer", "designer"].map(|id| bot(id, BotStatus::Idle, None));
    [travis, developer].into_iter().chain(idle).collect()
}

fn one_project() -> App {
    let mut app = app();
    app.update(listed(vec![open(3, shop(&["developer", "qa"]))]));
    app.update(Msg::Bots(bots(on("developer", BotStatus::Running, 61))));
    app
}

/// `app` in the factory acme.
fn named(mut app: App) -> App {
    app.update(Msg::Connected {
        daemon: "0.1.0".into(),
        factory: "acme".into(),
    });
    app
}

/// A run of Travis's in its own chat, and where it is.
fn leads_run(status: RunStatus) -> RunSummary {
    RunSummary {
        bot: "lead".into(),
        ..run(9, LEAD_CHAT, status)
    }
}

/// `csv-export` is picked, and Travis asks you something in its own chat.
fn asks_there() -> App {
    let mut app = three();
    app.open("csv-export");
    app.update(Msg::Runs(vec![leads_run(RunStatus::Waiting)]));
    let mut asked = ask(7, LEAD_CHAT, "cargo test", &["cargo test"]);
    asked.requested_by = "lead".into();
    app.update(Msg::Asks(vec![asked]));
    app
}

/// Three projects and twelve quiet ones, with the lead picked.
fn three() -> App {
    let mut app = app();
    let csv = ProjectInfo {
        about: ABOUT.into(),
        ..project("csv-export", &["developer", "qa", "designer"])
    };
    let ios = ProjectInfo {
        waits: true,
        about: "The iPhone app pairs over the same network.".into(),
        ..project("ios-pairing", &["ios-developer"])
    };
    let mut all: Vec<ProjectInfo> = quiet_ones().collect();
    all.extend([
        open(4, ios),
        open(3, csv),
        open(8, shop(&["developer", "reviewer"])),
    ]);
    app.update(listed(all));
    let mut bots = bots(on("developer", BotStatus::Waiting, 83));
    bots.push(on("ios-developer", BotStatus::Running, 91));
    app.update(Msg::Bots(bots));
    app
}

/// `csv-export`'s chat, with what you and Travis said there.
fn chat() -> App {
    let mut app = three();
    app.open("csv-export");
    let said = [
        (
            "you",
            "you",
            "semicolons, not commas: Excel needs them here",
        ),
        ("lead", "bot", "I put it on #83. #80 isn't touched by it."),
    ];
    for (seq, (author, kind, text)) in (1..).zip(said) {
        let mut said = message(seq, "csv-export", author, kind, text);
        said.run_id = (kind == "bot").then(|| "r9".into());
        app.update(posted(seq, &said));
    }
    app.update(Msg::Board(BoardMsg::Loaded(board("csv-export"))));
    app
}

fn to_a_card() -> App {
    let mut app = chat();
    type_text(&mut app, "@developer #82: the header row is missing");
    let message = app.outgoing().expect("a message to send");
    let plan = Plan {
        runs: vec![PlannedRun {
            card: Some(82),
            project: Some("csv-export".into()),
            ..planned("developer")
        }],
        card: Some(82),
        note: None,
    };
    app.composer.confirm(message, plan);
    app
}

/// You stopped Travis in the chat while developer worked on #83.
fn after_a_stop() -> App {
    let mut app = chat();
    app.update(Msg::Bots(bots(on("developer", BotStatus::Running, 83))));
    app.update(Msg::Runs(vec![run(9, "csv-export", RunStatus::Running)]));
    ctrl(&mut app, 'c');
    app.update(Msg::Runs(vec![run(9, "csv-export", RunStatus::Cancelled)]));
    app
}

/// Fifteen projects, `picked` among them, twelve quiet ones and nine bots.
fn fifteen(picked: &str) -> App {
    let mut app = app();
    let ids = [
        "developer",
        "qa",
        "reviewer",
        "designer",
        "ios-developer",
        "ios-designer",
        "domain-expert",
        "retro-bot",
    ];
    let mut all: Vec<ProjectInfo> = quiet_ones().collect();
    let older = (1..=8).map(|n| ProjectInfo {
        waits: n == 2,
        ..open(n, project(&format!("p-{n}"), &ids))
    });
    all.extend(older);
    all.extend([
        open(4, project("ios-pairing", &ids)),
        project("tax-reports", &ids),
        open(5, project("gift-cards", &ids)),
        ProjectInfo {
            waits: true,
            ..project("accounting-export", &ids)
        },
        open(3, project("customer-portal", &ids)),
        open(1, project("refunds", &ids)),
        open(8, shop(&ids)),
    ]);
    app.update(listed(all));
    let mut bots = bots(on("developer", BotStatus::Running, 61));
    bots.insert(2, on("ios-developer", BotStatus::Running, 83));
    let idle = ["ios-designer", "domain-expert", "retro-bot"];
    bots.extend(idle.map(|id| bot(id, BotStatus::Idle, None)));
    app.update(Msg::Bots(bots));
    app.open(picked);
    app
}

fn long_names() -> App {
    let mut app = app();
    let name = "customer-portal-for-the-nordic-wholesale";
    let of = |waits, name: &str| ProjectInfo {
        waits,
        ..open(12, project(name, &[]))
    };
    let asks = format!("a-{name}");
    app.update(listed(vec![
        of(false, name),
        of(true, &asks[..40]),
        shop(&[]),
    ]));
    let noted = |notes, bot: BotInfo| BotInfo { notes, ..bot };
    let long = "developer-of-the-nordic-customer-portals";
    app.update(Msg::Bots(vec![
        noted(1, bot("developer", BotStatus::Running, Some(152))),
        noted(1, bot("qa", BotStatus::Running, Some(153))),
        noted(2, bot("reviewer", BotStatus::Idle, None)),
        on(long, BotStatus::Running, 12_345),
        noted(
            2,
            bot(
                &long.replace("developer", "designer"),
                BotStatus::Running,
                None,
            ),
        ),
    ]));
    app
}

fn quiet() -> App {
    let mut app = three();
    app.focus = Focus::Navigating;
    for _ in 0..5 {
        press(&mut app, KeyCode::Down);
    }
    assert_eq!(app.screen, Screen::Quiet);
    app
}

/// The cards of each project, on the board of `picked`. A card's run has
/// its number.
fn board(picked: &str) -> BoardInfo {
    use CardColumn::{Backlog, Done, InProgress, Ready};
    let of = |project: &str, bot: &str, card: CardInfo| CardInfo {
        project: project.into(),
        assignee: Some(Actor::Bot(bot.into())),
        run: card.run.map(|run| CardRun {
            bot: bot.into(),
            ..run
        }),
        ..card
    };
    let csv = |bot, card| of("csv-export", bot, card);
    let ios = |card| of("ios-pairing", "ios-developer", card);
    let waits = |number, after, title| {
        let mut card = card(number, Ready, title);
        (card.blocked_by, card.waits_for) = (vec![after], vec![after]);
        card
    };
    let works = |number, status, title| running(card(number, InProgress, title), number, status);
    let mut semicolons = works(83, RunStatus::Waiting, "Semicolons, not commas");
    semicolons.description = "Excel in German and Norwegian opens a CSV with commas as one \
                              column. Shops there get semicolons."
        .into();
    let mut search = card(103, Ready, "Faster search");
    search = running(search, 160, RunStatus::Queued);
    let cards = vec![
        csv("developer", card(97, Backlog, "A month's orders")),
        of("shop", "designer", card(102, Backlog, "Dark mode")),
        csv(
            "developer",
            waits(84, 83, "Export button on the orders page"),
        ),
        of("shop", "developer", search),
        ios(waits(92, 91, "Unpair a lost phone")),
        csv("developer", semicolons),
        csv(
            "qa",
            works(82, RunStatus::Completed, "Check the file in Excel"),
        ),
        ios(works(91, RunStatus::Running, "Pair over the same network")),
        of(
            "shop",
            "developer",
            works(61, RunStatus::Failed, "Retry a payment"),
        ),
        csv(
            "developer",
            card(80, Done, "Export endpoint GET /orders.csv"),
        ),
        ios(card(88, Done, "Pair once, keep it paired")),
    ];
    let shown = |card: &CardInfo| picked == ALL || card.project == picked;
    BoardInfo {
        project: picked.into(),
        columns: five(),
        cards: cards.into_iter().filter(shown).collect(),
    }
}

fn on_board(mut app: App, picked: &str) -> App {
    app.show(Screen::Board, Focus::Within);
    app.update(Msg::Runs(vec![run(91, "#91", RunStatus::Running)]));
    app.update(Msg::Board(BoardMsg::Loaded(board(picked))));
    app.board.pick(83);
    app
}

/// Each state's screen at both sizes, with color and without, and the
/// sketch's rows of it at 80×24.
#[test]
fn the_projects_screens_as_drawn() {
    for (name, state) in STATES {
        for (width, height) in [SMALL, BIG] {
            for (t, colors) in [(Theme::color(), "color"), (Theme::plain(), "NO_COLOR")] {
                let mut app = state();
                app.update(Msg::Resized { width, height });
                let shown = rows(&buffer(&app, &t, width, height));
                println!("\n== {name}, {width}×{height}, {colors}\n");
                println!("{}", shown.join("\n"));
                let of_this = SKETCHES.iter().filter(|(state, _)| state == name);
                for (_, sketch) in of_this.filter(|_| (width, height) == SMALL) {
                    assert_holds(&shown, sketch, name);
                }
            }
        }
    }
    for (sketched, _) in SKETCHES {
        assert!(
            STATES.iter().any(|(name, _)| name == sketched),
            "{sketched}"
        );
    }
}

/// Under 64 columns there's no sidebar: the chat has its name and its bots.
#[test]
fn the_projects_screens_as_drawn_without_a_sidebar() {
    for (t, colors) in [(Theme::color(), "color"), (Theme::plain(), "NO_COLOR")] {
        let shown = rows(&buffer(&chat(), &t, 60, 20));
        println!(
            "\n== A project's chat, 60×20, {colors}\n\n{}",
            shown.join("\n")
        );
        assert_holds(&shown, NARROW, "its top");
    }
}

/// The lead is Travis on its cards, under the columns, on a card's page and
/// on the rule; every other bot has its id.
#[test]
fn the_lead_has_its_name_wherever_a_bot_is_named() {
    let holds = |app: &App, sketch: &str| {
        let shown = rows(&buffer(app, &Theme::color(), 80, 24));
        assert_holds(&shown, sketch, "the lead");
    };
    let mut app = on_board(three(), ALL);
    let mut led = card(98, CardColumn::Review, "Ask the shops");
    led.assignee = Some(Actor::Bot("lead".into()));
    led = running(led, 98, RunStatus::Interrupted);
    led.run.as_mut().expect("its run").bot = "lead".into();
    let mut all = board(ALL);
    all.cards.push(led);
    app.update(Msg::Board(BoardMsg::Loaded(all)));
    app.board.pick(98);
    let shown = rows(&buffer(&app, &Theme::color(), 200, 24)).join("\n");
    assert!(shown.contains(" ✹  Travis · ■ interrupted"), "{shown}");
    // Where the card has no room for it, the rows under the columns do.
    holds(&app, "   for         Travis");
    press(&mut app, KeyCode::Enter);
    holds(&app, "   #98 Ask the shops\n   review · ✹ Travis");
    // As its work comes in, while Travis is still in its copy.
    crate::tui::board::tests::written_on(&mut app, 98, &[("you", "you", "Is it right?")]);
    let mut all = app.board.info.clone().expect("the board");
    let led = all.cards.last_mut().expect("its card");
    led.coming = Some(forge_proto::CardComing {
        onto: "main".into(),
        folder: "/code/shop".into(),
        files: forge_proto::YourFiles::Along,
        now: forge_proto::ComingNow::Once {
            bots: vec!["lead".into(), "qa".into()],
            asks: false,
        },
    });
    app.update(Msg::Board(BoardMsg::Loaded(all)));
    holds(
        &app,
        "     ● comes in once Travis and qa are through · they work in the card's",
    );
    holds(
        &app,
        "   Leave a note: Travis reads it if it comes back · @ a bot to ask it",
    );

    let mut app = chat();
    type_text(&mut app, "@lead @qa how far is it?");
    confirm(&mut app, &["lead", "qa"]);
    let shown = rows(&buffer(&app, &Theme::color(), 80, 24)).join("\n");
    assert!(shown.contains("── starts Travis, qa · ⏎ start"), "{shown}");
}

const NARROW: &str = "   csv-export   with Travis, developer, qa, designer
   Customers can export their orders as CSV, so that
   their bookkeeping opens them without work by han… more

   ▌ you 01:00";

/// The sketch's rows of a state, as they are at 80×24.
const SKETCHES: &[(&str, &str)] = &[
    (
        "One project, the lead picked",
        "   ✹ Travis               │     Nothing here yet.
   ◆ waiting              │
                          │
   projects               │
   shop          3 left   │
                          │
   bots                   │
   ·✢· developer on #61   │
    ❋  qa                 │
    ✽  reviewer           │
    ✺  designer           │",
    ),
    (
        "The lead works",
        "   ✹ Travis     working   │     Nothing here yet.
   ◆ waiting              │",
    ),
    (
        "Something asks in the lead's chat, in a project",
        "   ✹ Travis    asks you   │   Customers can export their orders as CSV, so
   ◆ waiting              │   that their bookkeeping opens them without… more",
    ),
    (
        "The same, in the lead's chat",
        "   ✹ Travis               │     Nothing here yet.
   ◆ waiting              │",
    ),
    (
        "An `@` in the lead's chat",
        "     ✢ @developer   writes and fixes the code
     ❋ @qa          writes and fixes the code
     ✽ @reviewer    writes and fixes the code
     ✺ @designer    writes and fixes the code
       @all         every bot in the factory
       @you         yourself; starts nothing",
    ),
    (
        "A new factory, its form closed",
        "   Ask Travis for something · / commands · ! shell",
    ),
    (
        "A project's chat, one of three",
        "   ✹ Travis               │   Customers can export their orders as CSV, so
   ◆ waiting              │   that their bookkeeping opens them without… more
                          │
   projects               │   ▌ you 01:00
   shop          8 left   │   ▌ semicolons, not commas: Excel needs them here
   csv-export    3 left   │
   ios-pairing asks you   │   ✹ Travis 01:00
   12 quiet               │   │ I put it on #83. #80 isn't touched by it.
                          │
   its bots               │
    ✢  developer  ◆ #83   │
    ❋  qa                 │
    ✺  designer           │",
    ),
    (
        "A project's chat, nothing said yet",
        "   ✹ Travis               │   The iPhone app pairs over the same network.
   ◆ waiting              │
                          │     Nothing here yet.",
    ),
    (
        "A message that names a card",
        "── goes to #82, and starts developer · ⏎ start · esc edit ──────────────────────",
    ),
    (
        "One of fifteen projects",
        "   projects               │
   shop          8 left   │
   refunds       1 left   │
   customer-por… 3 left   │
   accounting… asks you   │
   ↓ 11 more   asks you   │
   12 quiet               │
                          │
   its bots               │
   ·✢· developer on #61   │
   ·✢· ios-deve… on #83   │",
    ),
    (
        "A list cut on both sides",
        "   ↑ 5 · ↓ 6   asks you   │
   12 quiet               │",
    ),
    (
        "The quiet ones, on their row",
        "   ios-pairing asks you   │       vat-2026                           dec 12
 › 12 quiet               │       stock-alerts                       dec 11",
    ),
    (
        "The quiet ones, in their list",
        "   ✹ Travis               │       csv-import                         dec 18
   ◆ waiting              │     › checkout-retry                     dec 17",
    ),
    (
        "A project's board",
        "   all 15   shop 8   csv-export   ios-pairing 4
   ‹ ready 1                  in progress 2              review 0 ›
   starts a card's bot
   #84 Export button on     › #83 Semicolons, not
       the orders page            commas
    ✢  waits for #83           ✢  ◆ asks you
                              #82 Check the file in
                                  Excel
                               ❋  qa · ◆ finished",
    ),
    (
        "The board of all",
        "   all   shop 8   csv-export 3   ios-pairing 4
   ‹ ready 3                  in progress 4              review 0 ›
   starts a card's bot
   #84 Export button on     › #83 Semicolons, not co…
       the orders page         ✢  ◆ asks you
    ✢  waits for #83              csv-export
       csv-export             #82 Check the file in …
   #103 Faster search          ❋  qa · ◆ finished
    ✢  ● queued                   csv-export
       shop                   #91 Pair over the same…
   #92 Unpair a lost phone    ·✢· ● working
    ✶  waits for #91              ios-pairing
       ios-pairing            1 more",
    ),
];
