//! The factory of docs/design/sidebar-screens.md on each of its six pages,
//! beside the sketch's rows, and every other page of Forge after them. To
//! print them:
//!
//! ```sh
//! cargo test -p forge --locked --bin forge the_places_as_drawn -- --nocapture --test-threads 1
//! cargo test -p forge --locked --bin forge every_other_page_as_drawn -- --nocapture --test-threads 1
//! ```

use super::pages::screens;
use super::{assert_holds, buffer, command_ask, file_ask, rows};
use crate::tui::activity::tests::called;
use crate::tui::app::tests::{message, posted};
use crate::tui::app::{App, Focus, Msg, Part, Screen};
use crate::tui::board::BoardMsg;
use crate::tui::board::tests::{arrives, card, five};
use crate::tui::keys::asks::tests::settle;
use crate::tui::keys::tests::{run, type_text};
use crate::tui::places::View;
use crate::tui::project::tests::{BIG, SMALL, SMALLEST, forty_cards};
use crate::tui::project_files::tests::{four, listed as files};
use crate::tui::projects::tests::{listed, project};
use crate::tui::theme::Theme;
use crate::tui::view::tests::bot;
use forge_proto::{
    ALL, Actor, BoardInfo, BotStatus, CardColumn, CardInfo, LEAD_CHAT, ProjectInfo, RunStatus,
    RunSummary,
};

const MIDDLING: (u16, u16) = (120, 32);
const SIZES: [(u16, u16); 4] = [SMALLEST, SMALL, MIDDLING, BIG];

const TEAM: [&str; 6] = ["lead", "developer", "mobile", "qa", "reviewer", "designer"];

const WRITES_SEMICOLONS: &str = "#83: the export writes semicolons now. The tests for the import \
                                 are next.";
const FAILED: &str = "#84 failed: the payment sandbox answered 503 three times. I stopped there, \
                      and nothing was charged.";

type State = (&'static str, fn() -> App);

const STATES: &[State] = &[
    ("A project's board", || {
        let mut app = acme();
        app.show(Screen::Project, Focus::Navigating);
        app
    }),
    ("A project's chat", || {
        let mut app = acme();
        app.go_to_chat("shop", Focus::Typing);
        type_text(&mut app, "Then start #88 as soon as #83 is in");
        app
    }),
    ("A bot's work", || {
        let mut app = acme();
        app.go_to_bot("developer", View::Work);
        arrives(&mut app, board(ALL));
        app.show(Screen::Work, Focus::Navigating);
        app
    }),
    ("Waiting", || {
        let mut app = acme();
        app.open_waiting();
        arrives(&mut app, board(ALL));
        settle(&mut app);
        app
    }),
    ("The factory's chat", || {
        let mut app = acme();
        app.go_to_chat(LEAD_CHAT, Focus::Typing);
        type_text(&mut app, "Yes, make it");
        app
    }),
    ("The places, with the keys", || {
        let mut app = acme();
        app.show(Screen::Project, Focus::Places);
        app
    }),
];

/// The factory of the sketches, on `shop`: three projects, two of which ask
/// you, six bots, what was said in two chats and three asks.
fn acme() -> App {
    let mut app = App::default();
    app.update(Msg::Connected {
        daemon: "0.1.0".into(),
        factory: "acme".into(),
    });
    let mut bots = TEAM.map(|id| bot(id, BotStatus::Idle, None));
    for bot in &mut bots {
        if ["developer", "mobile"].contains(&bot.id.as_str()) {
            bot.status = BotStatus::Running;
        }
    }
    app.update(Msg::Bots(bots.to_vec()));
    let asking = |name: &str| ProjectInfo {
        waits: true,
        ..project(name, &TEAM)
    };
    let shop = ProjectInfo {
        main: true,
        ..asking("shop")
    };
    let till = project("mobile till", &TEAM);
    app.update(listed(vec![till, asking("checkout"), shop]));
    app.go_to_project("shop");
    files(&mut app, four());
    app.go_to_project("shop");
    arrives(&mut app, board(ALL));
    let shops = board("shop");
    app.update(Msg::Board(BoardMsg::Loaded(shops)));
    say(&mut app);
    asks(&mut app);
    app
}

/// The cards of `of`, a project or all of them.
fn board(of: &str) -> BoardInfo {
    let mut cards = forty_cards();
    for card in &mut cards {
        card.project = "shop".into();
        // The sketches' bot for the phones has a shorter name.
        if card.assignee == Some(Actor::Bot("ios-developer".into())) {
            card.assignee = Some(Actor::Bot("mobile".into()));
            if let Some(run) = &mut card.run {
                run.bot = "mobile".into();
            }
        }
    }
    let address = card(41, CardColumn::Ready, "A second address");
    cards.push(CardInfo {
        project: "checkout".into(),
        ..address
    });
    cards.retain(|card| of == ALL || card.project == of);
    BoardInfo {
        project: of.into(),
        columns: five(),
        cards,
    }
}

/// What was said in `shop` and to the lead, and what developer did on two
/// cards.
fn say(app: &mut App) {
    let of = |number, status, said: &str| RunSummary {
        card: Some(number),
        said: Some(said.into()),
        ..run(number, "shop", status)
    };
    app.update(Msg::Runs(vec![
        of(83, RunStatus::Running, WRITES_SEMICOLONS),
        of(84, RunStatus::Failed, FAILED),
    ]));
    let said = [
        ("shop", "developer", FAILED, Some("r84")),
        (
            "shop",
            "lead",
            "Semicolons are on #83 now, and #88 waits for it.",
            None,
        ),
        (
            "shop",
            "you",
            "Does the export still open in Excel after that?",
            None,
        ),
        (
            "shop",
            "lead",
            "qa checks exactly that on #85. It needs your yes for one command before it can.",
            None,
        ),
        ("shop", "developer", WRITES_SEMICOLONS, Some("r83")),
        (
            LEAD_CHAT,
            "lead",
            "mobile till has two cards left, both with mobile. Nothing there waits for you.",
            None,
        ),
        (
            LEAD_CHAT,
            "you",
            "Customers ask for gift cards. Can we do that?",
            None,
        ),
        (
            LEAD_CHAT,
            "lead",
            "Yes. It touches the till and the checkout, so I'd make it a project of its own, gift \
             cards: designer first, developer after. #97 would move there from shop's backlog. \
             Shall I make it?",
            None,
        ),
    ];
    for (seq, (chat, who, text, run)) in (1..).zip(said) {
        let kind = if who == "you" { "you" } else { "bot" };
        let mut said = message(seq, chat, who, kind, text);
        said.run_id = run.map(Into::into);
        app.update(posted(seq, &said));
    }
    let calls = [
        ("r84", "edit_file", 1),
        ("r84", "run_command", 4),
        ("r83", "edit_file", 3),
        ("r83", "read_file", 14),
        ("r83", "run_command", 2),
    ];
    let calls = calls
        .into_iter()
        .flat_map(|(run, tool, count)| (0..count).map(move |_| (run, tool)));
    for (seq, (run, tool)) in (1..).zip(calls) {
        let on = match tool {
            "run_command" => "cargo test -p shop-export",
            _ => "src/export.rs",
        };
        let at = if run == "r84" { 1 } else { 5 };
        app.activity.take(&called(seq, at, run, tool, on));
    }
}

/// qa's command on #85, and two changes of a file.
fn asks(app: &mut App) {
    let of = |mut asked: forge_proto::ApprovalInfo, id, bot: &str, place: &str| {
        asked.id = id;
        asked.requested_by = bot.into();
        asked.channel = Some(place.into());
        asked.created_at_ms = i64::try_from(id).expect("few");
        asked
    };
    app.update(Msg::Asks(vec![
        of(command_ask(), 7, "qa", "#85"),
        of(file_ask(), 8, "reviewer", "#80"),
        of(file_ask(), 9, "designer", "checkout"),
    ]));
}

/// Prints `app` at each size, in color and without, and gives what it drew.
fn print(name: &str, app: &mut App) -> Vec<((u16, u16), Vec<String>)> {
    let mut all = Vec::new();
    for (width, height) in SIZES {
        app.update(Msg::Resized { width, height });
        for (t, colors) in [(Theme::color(), "color"), (Theme::plain(), "NO_COLOR")] {
            let shown = rows(&buffer(app, &t, width, height));
            println!("\n== {name}, {width}×{height}, {colors}\n");
            println!("{}", shown.join("\n"));
            all.push(((width, height), shown));
        }
    }
    all
}

/// Each page of the drawings, and the sketch's rows of it.
#[test]
fn the_places_as_drawn() {
    for (name, state) in STATES {
        for (size, shown) in print(name, &mut state()) {
            for (_, _, sketch) in SKETCHES.iter().filter(|s| s.0 == *name && s.1 == size) {
                assert_holds(&shown, sketch, name);
            }
        }
    }
    for (sketched, ..) in SKETCHES {
        let drawn = STATES.iter().any(|(name, _)| name == sketched);
        assert!(drawn, "{sketched}");
    }
}

/// The pages the drawings leave out, and all of them in the states a person
/// looks at: none is empty, and from 110 columns each has its sidebar.
#[test]
fn every_other_page_as_drawn() {
    let views: [State; 5] = [
        ("A project's files", || {
            let mut app = acme();
            app.show(Screen::ProjectFiles, Focus::Within);
            app
        }),
        ("A project's about", || {
            let mut app = acme();
            app.show(Screen::About, Focus::Within);
            app
        }),
        ("A bot's memory", || {
            let mut app = acme();
            app.go_to_bot("developer", View::Memory);
            app
        }),
        ("The factory's activity", || {
            let mut app = acme();
            app.go_to_factory(Part::Overview);
            app
        }),
        ("What the factory used", || {
            let mut app = acme();
            app.go_to_factory(Part::Used);
            app
        }),
    ];
    let views = views.into_iter().map(|(name, state)| (name, state()));
    for (name, mut app) in views.chain(screens()) {
        for ((width, _), shown) in print(name, &mut app) {
            let beside =
                shown[0].starts_with("   ◆ waiting") || shown[0].starts_with(" › ◆ waiting");
            // Without a factory nothing can wait.
            let none = name.starts_with("new-factory");
            if width >= MIDDLING.0 && !none {
                assert!(beside, "{name}, {width}:\n{}", shown.join("\n"));
            }
            assert!(shown.iter().any(|row| !row.is_empty()), "{name}");
        }
    }
}

/// The sketch's rows of a page at a size, a bot's face as the spark it has
/// until card #195.
const SKETCHES: &[(&str, (u16, u16), &str)] = &[
    (
        "A project's board",
        SMALLEST,
        "   shop   board  chat  files  about        ◆ 3 waiting ^o
──────────━━━━━─────────────────────────────────────────────
   ‹ backlog 11 · ready 3                       done 21 ›
   in progress 4                 review 1
   #83 Semicolons, not commas    #80 Refund a part of an
    ✢  ● working                     order
   #84 Retry a failed payment     ✽  ◆ finished
    ✢  × failed
   #85 Check the file in
       Excel
    ❋  ◆ asks you
   #86 Pair on the same
       network
    ✤  ● working


────────────────────────────────────────────────────────────
   Write to shop · @ a bot · / commands
────────────────────────────────────────────────────────────
   esc projects and bots   ←/→ view   ⏎ cards        ● on",
    ),
    (
        "A project's board",
        MIDDLING,
        "   ◆ waiting               3 │   board   chat   files   about
                             ├───━━━━━──────────────────────────────────────────────────────────────────────────────────
   projects                  │
 › shop           ◆ asks you │   ‹ backlog 11                                                               done 21 ›
   checkout       ◆ asks you │
   mobile till               │   ready 3                       in progress 4                 review 1
                             │
   bots                      │   #88 Tax rates for 2026        #83 Semicolons, not commas    #80 Refund a part of an
    ✹  lead                  │    ✢  waits for #83              ✢  ● working                     order
    ✢  developer             │                                                                ✽  ◆ finished
    ✤  mobile                │   #90 Unpair a lost phone       #84 Retry a failed payment",
    ),
    (
        "A project's chat",
        MIDDLING,
        "
    ✢  developer
     │ #83: the export writes semicolons now. The tests for the import are next.
       · 3 edits · 14 reads · 2 commands
    ✢  working…
",
    ),
    (
        "A bot's work",
        SMALL,
        "     ✢     shop
           #83 Semicolons, not commas                               ● working
           │ #83: the export writes semicolons now. The tests for the import
           │ are next.
             · 3 edits · 14 reads · 2 commands
             $ cargo test -p shop-export
",
    ),
    (
        "Waiting",
        SMALL,
        "
    ✽  reviewer · shop · #80 Refund a part of an order
    ✺  designer · checkout
",
    ),
    (
        "The factory's chat",
        SMALL,
        "

    ✹  lead
     │ mobile till has two cards left, both with mobile. Nothing there waits
     │ for you.

     ▌ you
     ▌ Customers ask for gift cards. Can we do that?

    ✹  lead
     │ Yes. It touches the till and the checkout, so I'd make it a project of
     │ its own, gift cards: designer first, developer after. #97 would move
     │ there from shop's backlog. Shall I make it?
────────────────────────────────────────────────────────────────────────────────
   Yes, make it
────────────────────────────────────────────────────────────────────────────────
   ⏎ send to lead   @ a bot   esc then ←/→ view                 ● Forge is on",
    ),
    (
        "The places, with the keys",
        SMALLEST,
        "   ◆ waiting               3

   projects
 › shop           ◆ asks you
   checkout       ◆ asks you
   mobile till

   bots
    ✹  lead
    ✢  developer
    ✤  mobile
    ❋  qa
    ✽  reviewer
    ✺  designer

   knowledge
   factory              acme
   settings
────────────────────────────────────────────────────────────
   ↑/↓ project or bot   ⏎ open   ^o what waits       ● on",
    ),
];
