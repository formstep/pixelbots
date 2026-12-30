//! The factory that docs/design/sidebar-screens.md draws: three projects,
//! two of which ask you, six bots, what was said in two chats and three
//! asks.

use super::super::command_ask;
use crate::tui::activity::tests::{call, event};
use crate::tui::app::tests::{message, posted};
use crate::tui::app::{App, Msg};
use crate::tui::board::BoardMsg;
use crate::tui::board::tests::{arrives, card, five, running};
use crate::tui::keys::asks::tests::{mention_ask, written_in};
use crate::tui::keys::tests::run;
use crate::tui::not_done::tests::{but, done_ask};
use crate::tui::project_files::tests::{four, listed as files};
use crate::tui::projects::tests::{listed, project};
use crate::tui::stands;
use crate::tui::view::tests::bot;
use forge_proto::{
    ALL, Actor, ApprovalInfo, Ask, AskTarget, BoardInfo, BotStatus, BranchFile, CardColumn,
    CardInfo, ComesIn, DoneBranch, EditedFile, LEAD_CHAT, LineCount, ProjectInfo, RunStatus,
    RunSummary, Standing, StepStatus, YourFiles,
};

const TEAM: [&str; 6] = ["lead", "developer", "mobile", "qa", "reviewer", "designer"];

const READS_WELL: &str = "It reads well and its tests pass. One note on rounding is on the card.";

/// The factory, on `shop`.
pub fn acme() -> App {
    let mut app = App::default();
    app.update(Msg::Connected {
        daemon: "0.1.0".into(),
        factory: "acme".into(),
    });
    let mut bots = TEAM.map(|id| bot(id, BotStatus::Idle, None));
    for bot in &mut bots {
        // The document draws `+ new project` apart ("Something new").
        bot.proposes_projects = false;
        if ["developer", "mobile"].contains(&bot.id.as_str()) {
            bot.standing = Some(Standing::Working);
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
    app.update(Msg::Board(BoardMsg::Loaded(board("shop"))));
    app.update(Msg::Runs(runs()));
    say(&mut app);
    act(&mut app);
    app.update(Msg::Asks(asks()));
    app
}

/// The cards of `of`, a project or all of them.
pub fn board(of: &str) -> BoardInfo {
    let mut cards = shops();
    cards.extend(checkouts());
    cards.retain(|card| of == ALL || card.project == of);
    BoardInfo {
        project: of.into(),
        columns: five(),
        cards: stands::cards(cards),
    }
}

/// `card`, for `bot` or nobody.
fn of(bot: Option<&str>, mut card: CardInfo) -> CardInfo {
    card.assignee = bot.map(|bot| Actor::Bot(bot.into()));
    if let (Some(run), Some(bot)) = (&mut card.run, bot) {
        run.bot = bot.into();
    }
    card
}

/// `card`, which waits for `on`.
fn after(on: u64, mut card: CardInfo) -> CardInfo {
    (card.blocked_by, card.waits_for) = (vec![on], vec![on]);
    card
}

fn shops() -> Vec<CardInfo> {
    use CardColumn::{Backlog, Done, InProgress, Ready, Review};
    let (developer, mobile) = (Some("developer"), Some("mobile"));
    let (qa, designer) = (Some("qa"), Some("designer"));
    let backlog = [
        (97, designer, "Gift cards"),
        (98, designer, "Dark mode for the till"),
        (99, None, "Print a receipt twice"),
        (101, developer, "Sort customers by name"),
        (102, None, "Export to PDF"),
        (103, designer, "A discount by code"),
        (104, None, "Stock count on the till"),
        (105, mobile, "Remember the last printer"),
        (106, None, "An idea"),
        (107, None, "Another idea"),
        (108, None, "One more"),
    ];
    let backlog = backlog.map(|(number, bot, title)| of(bot, card(number, Backlog, title)));
    let works = |number, bot, column, status, title| {
        of(bot, running(card(number, column, title), number, status))
    };
    let on_the_way = [
        after(83, card(88, Ready, "Tax rates for 2026")),
        after(86, of(mobile, card(90, Ready, "Unpair a lost phone"))),
        after(83, card(91, Ready, "Faster search")),
        works(
            83,
            developer,
            InProgress,
            RunStatus::Running,
            "Semicolons, not commas",
        ),
        works(
            84,
            developer,
            InProgress,
            RunStatus::Failed,
            "Retry a failed payment",
        ),
        works(
            85,
            qa,
            InProgress,
            RunStatus::Waiting,
            "Check the file in Excel",
        ),
        works(
            86,
            mobile,
            InProgress,
            RunStatus::Running,
            "Pair on the same network",
        ),
        works(
            80,
            Some("reviewer"),
            Review,
            RunStatus::Completed,
            "Refund a part of an order",
        ),
    ];
    // What was done last came last into the column.
    let long_done = (1..=13).map(|number| {
        let bot = if number <= 4 { developer } else { None };
        of(bot, card(number, Done, "Long done"))
    });
    let done = [
        (71, developer, "Log in with a code"),
        (72, designer, "Empty cart message"),
        (73, mobile, "A till on two phones"),
        (74, developer, "Round to the cent"),
        (75, developer, "A receipt by mail"),
        (77, qa, "Search by customer"),
        (78, developer, "Export endpoint"),
        (79, developer, "Paginate GET /orders"),
    ];
    let done = done.map(|(number, bot, title)| of(bot, card(number, Done, title)));
    let all = backlog.into_iter().chain(on_the_way).chain(long_done);
    let its = |card| CardInfo {
        project: "shop".into(),
        ..card
    };
    all.chain(done).map(its).collect()
}

fn checkouts() -> [CardInfo; 2] {
    let pay = running(
        card(40, CardColumn::InProgress, "Apple Pay on the web"),
        40,
        RunStatus::Waiting,
    );
    let address = card(41, CardColumn::Ready, "A second address");
    [of(Some("designer"), pay), after(40, address)].map(|card| CardInfo {
        project: "checkout".into(),
        ..card
    })
}

/// developer's two runs on cards of `shop`, and reviewer's.
fn runs() -> Vec<RunSummary> {
    let of = |number, bot: &str, status, said: &str| RunSummary {
        bot: bot.into(),
        card: Some(number),
        said: Some(said.into()),
        ..run(number, &format!("#{number}"), status)
    };
    vec![
        of(
            83,
            "developer",
            RunStatus::Running,
            "The export writes semicolons now. The tests for the import are next.",
        ),
        of(
            84,
            "developer",
            RunStatus::Failed,
            "The payment sandbox answered 503 three times. I stopped there, and nothing was \
             charged.",
        ),
        of(80, "reviewer", RunStatus::Completed, READS_WELL),
        // It works as you, which its ask says.
        RunSummary {
            mode: "interactive".into(),
            ..of(85, "qa", RunStatus::Waiting, "")
        },
    ]
}

/// What was said in `shop` and to the lead.
fn say(app: &mut App) {
    let said = [
        (
            "shop",
            "reviewer",
            "#80 reads well and its tests pass. One note on rounding is on the card. It's \
             finished if you say so.",
            Some("in-shop-80"),
        ),
        (
            "shop",
            "developer",
            "#84 failed: the payment sandbox answered 503 three times. I stopped there, and \
             nothing was charged.",
            Some("in-shop-84"),
        ),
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
        (
            "shop",
            "developer",
            "#83: the export writes semicolons now. The tests for the import are next.",
            Some("in-shop-83"),
        ),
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
        // It ran in this chat, so what it did stands under it.
        said.reply = run.map(|_| 0);
        app.update(posted(seq, &said));
    }
}

/// What the runs did, one command of which failed.
fn act(app: &mut App) {
    // Each card's by its run, and in shop's chat after its message there.
    let calls = [
        (80, 1, "read_file", 14),
        (80, 1, "run_command", 1),
        (84, 2, "edit_file", 1),
        (84, 2, "run_command", 4),
        (83, 6, "edit_file", 3),
        (83, 6, "read_file", 14),
        (83, 6, "run_command", 2),
    ];
    let runs = calls.into_iter().flat_map(|(card, at, tool, count)| {
        let runs = [format!("r{card}"), format!("in-shop-{card}")];
        runs.map(|run| (run, at, tool, count))
    });
    let mut seq = 0;
    for (run, at, tool, count) in runs {
        for nth in 1..=count {
            seq += 1;
            let on = match tool {
                "run_command" => "cargo test -p shop-export",
                _ => "src/export.rs",
            };
            let mut did = call(&run, tool, on);
            if tool == "run_command" && nth == 4 {
                did.status = StepStatus::Failed;
            }
            app.activity.take(&event(seq, at, &did));
        }
    }
}

/// qa's command on #85, whether reviewer's work on #80 is done, and what
/// designer asks on #40.
fn asks() -> Vec<ApprovalInfo> {
    let of = |mut asked: ApprovalInfo, id, bot: &str, card: u64| {
        asked.id = id;
        asked.requested_by = bot.into();
        asked.channel = Some(format!("#{card}"));
        asked.created_at_ms = i64::try_from(id).expect("few");
        asked
    };
    let mut command = of(command_ask(), 7, "qa", 85);
    command.run = Some(85);
    if let Ask::Permission(asked) = &mut command.ask {
        asked.reason = Some("check the export".into());
        if let AskTarget::Command { cwd, .. } = &mut asked.target {
            *cwd = "~/code/shop".into();
        }
    }
    let mut which = of(
        written_in(mention_ask(9), "#40", Some("m40")),
        9,
        "designer",
        40,
    );
    if let Ask::Mention(asked) = &mut which.ask {
        asked.bot = "designer".into();
        asked.text = "Which button goes on the cart page?".into();
    }
    vec![command, of(finished(), 8, "reviewer", 80), which]
}

fn finished() -> ApprovalInfo {
    let edited = |path: &str, added, removed| EditedFile {
        path: path.into(),
        lines: Some(LineCount { added, removed }),
        deleted: false,
    };
    let files = vec![
        edited("src/refund.rs", 84, 3),
        edited("tests/refund.rs", 41, 2),
    ];
    but(done_ask(8), |done| {
        done.title = "Refund a part of an order".into();
        done.works_on = Some("reviewer".into());
        done.starts.clear();
        if let Some(said) = &mut done.said {
            said.bot = "reviewer".into();
            said.text = READS_WELL.into();
        }
        let on_it = |file| BranchFile { file, both: false };
        done.branch = Some(DoneBranch {
            name: "forge/card-80".into(),
            onto: "main".into(),
            changed: None,
            files: Some(files.iter().cloned().map(on_it).collect()),
            new: Vec::new(),
            comes_in: Some(ComesIn {
                checks: vec!["cargo test".into()],
                after: None,
                ahead: 0,
                folder: "~/code/shop".into(),
                yours: YourFiles::Along,
                in_the_way: Vec::new(),
                gone: false,
                unlinked: false,
            }),
            by_pull_request: false,
        });
        done.edited = files;
    })
}
