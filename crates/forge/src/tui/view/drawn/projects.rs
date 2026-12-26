//! The screens for the lead's tab (docs/design/project-page-screens.md, parts
//! 6 and 7): the lead's chat, what's said in a project, and a new factory,
//! where the lead is alone. A project's page is `project`'s, and the page of
//! all projects is `overview`'s.

use super::{assert_holds, buffer, in_80_columns, rows};
use crate::tui::app::tests::{message, posted};
use crate::tui::app::{App, Msg};
use crate::tui::board::BoardMsg;
use crate::tui::board::tests::{card, five, running};
use crate::tui::first_launch::tests as launch;
use crate::tui::keys::asks::tests::{ask, settle};
use crate::tui::keys::tests::{confirm, ctrl, planned, press, run, type_text};
use crate::tui::messages::tests::none_said;
use crate::tui::projects::tests::{listed, project, shop};
use crate::tui::theme::Theme;
use crate::tui::to_card::Plan;
use crate::tui::view::tests::{app, bot};
use forge_proto::{
    Actor, BoardInfo, BotInfo, BotStatus, CardColumn, CardInfo, LEAD_CHAT, PlannedRun, ProjectInfo,
    RunStatus, RunSummary,
};
use ratatui::crossterm::event::KeyCode;

type State = (&'static str, fn() -> App);

const SMALL: (u16, u16) = (80, 24);
const BIG: (u16, u16) = (120, 40);

const STATES: &[State] = &[
    ("The lead's chat", one_project),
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
    ("The only project", || {
        let mut app = one_project();
        app.go_to_project("shop");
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
    ("A project's chat, nothing said yet", || {
        let mut app = three();
        app.open("ios-pairing");
        app
    }),
    ("A message that names a card", to_a_card),
    ("After ^c", after_a_stop),
    ("A name of 40 columns", long_name),
    ("The projects not loaded", || {
        let mut app = one_project();
        app.projects = crate::tui::projects::Projects::default();
        app.open("@developer");
        app
    }),
];

const ABOUT: &str = "Customers can export their orders as CSV, so that their bookkeeping opens \
                     them without work by hand. It begins with one shop's orders of a month, and \
                     an accountant in Oslo and one in Berlin try each version before it's out.";

pub(super) fn open(count: u32, project: ProjectInfo) -> ProjectInfo {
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

pub(super) fn on(id: &str, status: BotStatus, card: u64) -> BotInfo {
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
    for chat in [LEAD_CHAT, "shop"] {
        none_said(&mut app, chat);
    }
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

/// Three projects and twelve quiet ones, in the lead's chat.
pub(super) fn three() -> App {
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
    for chat in [LEAD_CHAT, "ios-pairing"] {
        none_said(&mut app, chat);
    }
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
pub(super) fn fifteen(picked: &str) -> App {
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

fn long_name() -> App {
    let mut app = app();
    let name = "customer-portal-for-the-nordic-wholesale";
    app.update(listed(vec![open(12, project(name, &[]))]));
    app.open(name);
    app.update(Msg::Board(BoardMsg::Loaded(board(name))));
    app
}

/// The cards of `project`: one that asks you and one that's finished. A
/// card's run has its number.
fn board(project: &str) -> BoardInfo {
    let works = |number, status, title| {
        let card = running(card(number, CardColumn::InProgress, title), number, status);
        CardInfo {
            project: project.into(),
            ..card
        }
    };
    BoardInfo {
        project: project.into(),
        columns: five(),
        cards: vec![
            works(83, RunStatus::Waiting, "Semicolons, not commas"),
            works(82, RunStatus::Completed, "Check the file in Excel"),
        ],
    }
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

/// The lead is Travis on its cards, on a card's page and on the rule; every
/// other bot has its id.
#[test]
fn the_lead_has_its_name_wherever_a_bot_is_named() {
    let holds = |app: &mut App, sketch: &str| {
        assert_holds(&in_80_columns(app, &Theme::color()), sketch, "the lead");
    };
    let mut app = three();
    app.go_to_project("shop");
    let mut led = card(98, CardColumn::Review, "Ask the shops");
    led.assignee = Some(Actor::Bot("lead".into()));
    let mut shops = board("shop");
    shops.cards.push(led.clone());
    app.update(Msg::Board(BoardMsg::Loaded(shops.clone())));
    let shown = rows(&buffer(&app, &Theme::color(), 200, 24)).join("\n");
    assert!(shown.contains(" ✹  Travis"), "{shown}");
    led = running(led, 98, RunStatus::Interrupted);
    led.run.as_mut().expect("its run").bot = "lead".into();
    *shops.cards.last_mut().expect("its card") = led;
    app.update(Msg::Board(BoardMsg::Loaded(shops.clone())));
    app.open_card(98);
    let top = "   #98 Ask the shops\n   shop · review · ✹ Travis";
    holds(&mut app, top);
    // As its work comes in, while Travis is still in its copy.
    crate::tui::board::tests::written_on(&mut app, 98, &[("you", "you", "Is it right?")]);
    let led = shops.cards.last_mut().expect("its card");
    led.coming = Some(forge_proto::CardComing {
        onto: "main".into(),
        folder: "/code/shop".into(),
        files: forge_proto::YourFiles::Along,
        now: forge_proto::ComingNow::Once {
            bots: vec!["lead".into(), "qa".into()],
            asks: false,
        },
    });
    app.update(Msg::Board(BoardMsg::Loaded(shops)));
    holds(
        &mut app,
        "     ● comes in once Travis and qa are through · they work in the card's",
    );
    holds(
        &mut app,
        "   Leave a note: Travis reads it if it comes back · @ a bot to ask it",
    );

    let mut app = chat();
    type_text(&mut app, "@lead @qa how far is it?");
    confirm(&mut app, &["lead", "qa"]);
    let shown = rows(&buffer(&app, &Theme::color(), 80, 24)).join("\n");
    assert!(shown.contains("── starts Travis, qa · ⏎ start"), "{shown}");
}

/// The sketch's rows of a state, as they are at 80×24.
const SKETCHES: &[(&str, &str)] = &[
    (
        "The lead's chat",
        "   ✹ Travis  projects  knowledge  factory  settings        ◆ 0 waiting   acme
───━━━━━━━━─────────────────────────────────────────────────────────────────────
     Nothing here yet.",
    ),
    (
        "The lead works",
        "   ✢ Travis  projects  knowledge  factory  settings        ◆ 0 waiting   acme",
    ),
    (
        "Something asks in the lead's chat, in a project",
        "   ✹ Travis  projects  knowledge  factory  settings     ◆ 1 waiting ^o   acme
─────────────━━━━━━━━───────────────────────────────────────────────────────────",
    ),
    (
        "The same, in the lead's chat",
        "   ✹ Travis  projects  knowledge  factory  settings        ◆ 1 waiting   acme
───━━━━━━━━─────────────────────────────────────────────────────────────────────
     Nothing here yet.",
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
        "   csv-export · chat

   ▌ you 01:00
   ▌ semicolons, not commas: Excel needs them here

   ✹ Travis 01:00
   │ I put it on #83. #80 isn't touched by it.",
    ),
    (
        "A project's chat, nothing said yet",
        "   ios-pairing · chat

     Nothing here yet.",
    ),
    (
        "A message that names a card",
        "── goes to #82, and starts developer · ⏎ start · esc edit ──────────────────────",
    ),
];
