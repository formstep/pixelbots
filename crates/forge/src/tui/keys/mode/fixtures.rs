//! An app in every mode the keys can be in, and on every screen, by name:
//! what the tests of the keys, the footer and the drawn screens go through.

use crate::tui::app::{App, Focus, Msg, Part, Screen};
use crate::tui::first_launch::tests::{answering, asking, picking};
use crate::tui::install::tests::{preview, shown};
use crate::tui::keys::asks::tests::{
    ask, budget_ask, mention_ask, settle, show, skill_change_ask, written_in,
};
use crate::tui::keys::project::tests::on_board;
use crate::tui::keys::tests::{press, run, type_text, with_bots};
use crate::tui::knowledge::KnowledgeMsg;
use crate::tui::knowledge::tests::knowledge as documents;
use crate::tui::memory::tests::{listed, memory};
use crate::tui::new_factory::tests::{asked, naming};
use crate::tui::not_done::tests as done;
use crate::tui::page_prompt::tests as prompts;
use crate::tui::places::{Place, View};
use crate::tui::saying_no::tests as no;
use crate::tui::secrets::tests::on_secrets;
use crate::tui::settings::Setting;
use crate::tui::settings::lines::Line;
use crate::tui::settings::lines::tests::{on_factory, select as select_line};
use crate::tui::settings::tests::{on_settings, select};
use crate::tui::wanted::Wanted;
use crate::tui::work::tests::at_work;
use forge_proto::RunStatus;
use ratatui::crossterm::event::KeyCode;
use std::time::Instant;

pub(super) fn on(screen: Screen, focus: Focus) -> App {
    let mut app = with_bots();
    app.show(screen, focus);
    app
}

fn knowledge() -> App {
    let mut app = on(Screen::Knowledge, Focus::Within);
    app.update(Msg::Knowledge(KnowledgeMsg::Listed(documents())));
    app.update(Msg::Knowledge(KnowledgeMsg::Shown {
        id: 1,
        text: Ok("# Glossary\n".repeat(40)),
    }));
    app
}

pub(crate) fn runs(tab: Part) -> App {
    let mut app = with_bots();
    let mut running = run(1, "all", RunStatus::Running);
    running.tainted = true;
    app.update(Msg::Runs(vec![
        running.clone(),
        run(2, "all", RunStatus::Completed),
    ]));
    app.open_part(Part::Runs);
    // Its steps, a failed one and one whose outcome is unknown too.
    let detail = crate::tui::view::tests::detail(&running);
    app.update(Msg::Run(Box::new(detail)));
    app.show_part(tab);
    if tab == Part::Overview {
        // One with its file, rules and guards, and no Mac to run it.
        use crate::tui::routines::RoutinesMsg;
        use forge_proto::{RoutineAction, RoutineInfo, RoutineList};
        let review = RoutineInfo {
            name: "review".into(),
            on: forge_proto::TriggerKind::Commit,
            when: "on a commit to main".into(),
            project: None,
            action: RoutineAction::Bot {
                bot: "reviewer".into(),
            },
            instruction: "Review the diff.".into(),
            guards: vec!["once for each event".into()],
            switch: forge_proto::RoutineSwitch::On,
            last: None,
            next_ms: None,
        };
        app.update(Msg::Routines(RoutinesMsg::Listed(RoutineList {
            host: None,
            here: false,
            this_mac: Some("erik-mbp".into()),
            paused_at_ms: None,
            routines: vec![review],
        })));
        app.open_routines();
    }
    if tab == Part::Log {
        let event = |seq| forge_proto::EventRecord {
            seq,
            factory: "acme".into(),
            ts_ms: seq,
            kind: "run.queued".into(),
            subject: String::new(),
            data: serde_json::json!({}),
        };
        app.update(Msg::Log {
            search: String::new(),
            events: vec![event(1), event(2)],
        });
    }
    app
}

fn memories() -> App {
    let mut app = with_bots();
    app.go_to_bot("developer", View::Memory);
    app.update(listed(vec![
        memory(1, "uses SQLite"),
        memory(2, "port 8080"),
    ]));
    app
}

/// The chat with a bot at work and one queued, and a message of its
/// run with what it did, one call failed: what the chat's details fold.
pub(crate) fn worked() -> App {
    use crate::tui::activity::tests::{call, event};
    use crate::tui::app::tests::{message, posted};
    use crate::tui::view::tests::face_of;
    use forge_proto::{BotInfo, BotStatus, StepStatus};
    let mut app = with_bots();
    let bot = |id: &str, status, run| BotInfo {
        id: id.into(),
        name: id.into(),
        description: String::new(),
        face: face_of(id),
        status,
        standing: crate::tui::stands::bot(status),
        run: Some(run),
        card: None,
        notes: 0,
        proposes_projects: false,
        proposes_bots: false,
    };
    app.update(Msg::Bots(vec![
        bot("lead", BotStatus::Queued, 2),
        bot("developer", BotStatus::Running, 1),
    ]));
    app.update(Msg::Runs(vec![run(1, "all", RunStatus::Running)]));
    let mut said = message(10, "all", "developer", "bot", "I'll run the tests.");
    said.run_id = Some("r1".into());
    app.update(posted(10, &said));
    let mut failed = call("r1", "run_command", "cargo test --workspace --locked");
    failed.status = StepStatus::Failed;
    let read = call("r1", "read_file", "crates/forge/src/tui/view/chat.rs");
    app.update(Msg::Activity(vec![
        event(1, 20, &failed),
        event(2, 30, &read),
    ]));
    app
}

/// `shop`, one of two projects, with the keys on `focus` of its `view`.
fn in_shop(view: View, focus: Focus) -> App {
    let mut app = on_board();
    app.go_to_view(&Place::Project("shop".into()), Some(view), focus);
    app
}

/// `app` in a terminal wide enough for the sidebar.
fn wide(mut app: App) -> App {
    app.update(Msg::Resized {
        width: 120,
        height: 32,
    });
    app
}

/// `app`, among the places, once the arrows took it to `+ new project`.
fn on_new_project(mut app: App) -> App {
    while app.on_new() != Some(Wanted::Project) {
        press(&mut app, KeyCode::Down);
    }
    app
}

/// A card open with its activity loaded, which its details fold away.
fn opened() -> App {
    use crate::tui::board::BoardMsg;
    let mut app = on_board();
    press(&mut app, KeyCode::Enter);
    let card = app.board.current().cloned().expect("a card on the board");
    let event = |seq, kind: &str| forge_proto::EventRecord {
        seq,
        factory: "acme".into(),
        ts_ms: 0,
        kind: kind.into(),
        subject: format!("card:{}", card.number),
        data: serde_json::json!({ "column": "backlog", "run": 152, "bot": "developer", "by": "you" }),
    };
    app.update(Msg::Board(BoardMsg::Opened(Box::new(
        forge_proto::CardDetail {
            columns: Vec::new(),
            card: card.clone(),
            description_by: card.created_by.clone(),
            tainted: false,
            activity: vec![event(1, "card.created"), event(2, "card.started")],
            works: None,
        },
    ))));
    crate::tui::board::tests::written_on(&mut app, 64, &[("you", "you", "And?")]);
    app
}

fn card(asks: Vec<forge_proto::ApprovalInfo>) -> App {
    let mut app = with_bots();
    app.open("shop");
    show(&mut app, asks);
    app
}

fn permission() -> App {
    card(vec![ask(7, "shop", "cargo test", &["cargo test"])])
}

/// A chat of `messages`, three of which fit on screen at 80×24, and
/// the card of a mention in message `id`.
fn mentioned(messages: i64, id: &str) -> App {
    let mut app = crate::tui::messages::tests::opened_in("shop", messages, (80, 24));
    // As it is once an ask comes: `○ starting…` leaves the keys less room.
    app.update(Msg::Connected {
        daemon: "0.1.0".into(),
        factory: "acme".into(),
    });
    show(&mut app, vec![written_in(mention_ask(8), "shop", Some(id))]);
    app
}

pub(in crate::tui) type Fixture = (&'static str, fn() -> App);

/// An app in every mode the keys can be in, and on every screen.
pub(in crate::tui) const FIXTURES: &[Fixture] = &[
    (
        "a warning",
        crate::tui::dialog::tests::discarding_by_command,
    ),
    ("a warning on runs", crate::tui::dialog::tests::discarding),
    ("deleting a memory", crate::tui::dialog::tests::forgetting),
    ("deleting a secret", crate::tui::dialog::tests::unsetting),
    (
        "disconnecting a server",
        crate::tui::dialog::tests::disconnecting,
    ),
    ("a form, writing", crate::tui::dialog::form::tests::writing),
    ("a form, picking", crate::tui::dialog::form::tests::picking),
    (
        "a form, filled in",
        crate::tui::dialog::form::tests::filled_in,
    ),
    ("a form, refused", crate::tui::dialog::form::tests::refused),
    ("a form, sent", crate::tui::dialog::form::tests::sent),
    (
        "a form, missing a part",
        crate::tui::dialog::form::tests::missing,
    ),
    (
        "a form, two lists",
        crate::tui::dialog::form::tests::with_forty_cards,
    ),
    ("typing, empty", with_bots),
    ("typing, a message", || {
        let mut app = with_bots();
        type_text(&mut app, "hi");
        app
    }),
    ("typing, a shell line", || {
        let mut app = with_bots();
        type_text(&mut app, "!ls");
        app
    }),
    ("typing, a bot's steps above", || {
        let mut app = worked();
        type_text(&mut app, "thanks");
        app
    }),
    ("typing, a long ! output above", || {
        use crate::tui::app::tests::{message, posted};
        let mut app = with_bots();
        let printed: Vec<String> = (1..=30).map(|n| format!("test case {n} ... ok")).collect();
        let text = format!("$ cargo test\n{}\n[exit code 0]", printed.join("\n"));
        app.update(posted(5, &message(5, "all", "you", "shell", &text)));
        type_text(&mut app, "thanks");
        app
    }),
    ("confirming the runs a message starts", || {
        let mut app = worked();
        type_text(&mut app, "@developer @lead look");
        crate::tui::keys::tests::confirm(&mut app, &["developer", "lead"]);
        app
    }),
    ("completing a command", || {
        let mut app = with_bots();
        type_text(&mut app, "/");
        app
    }),
    ("under the board, empty", || {
        prompts::written(on_board(), "")
    }),
    ("under the board, a message", || {
        prompts::written(on_board(), "split it")
    }),
    ("under the board, a shell line", || {
        prompts::written(on_board(), " !ls")
    }),
    ("under the board, confirming", prompts::confirming),
    ("under the board, completing a name", || {
        prompts::written(on_board(), "@")
    }),
    ("under the board, after a message", prompts::sent),
    ("under the board, refused", prompts::refused),
    ("under an open card, a message", || {
        prompts::written(prompts::on_an_open_card(), "split it")
    }),
    ("under the knowledge, a message", || {
        prompts::written(knowledge(), "split it")
    }),
    ("under the runs, a message", || {
        prompts::written(runs(Part::Runs), "again")
    }),
    ("under the routines, a message", || {
        prompts::written(runs(Part::Overview), "again")
    }),
    ("under the log, a message", || {
        prompts::written(runs(Part::Log), "again")
    }),
    ("under the settings, a message", || {
        prompts::written(on_settings(), "again")
    }),
    ("navigating the chat", || {
        on(Screen::Chat, Focus::Navigating)
    }),
    ("navigating the factory's chat, something waits", || {
        let mut app = on(Screen::Chat, Focus::Navigating);
        app.update(Msg::Runs(vec![run(7, "all", RunStatus::Interrupted)]));
        app
    }),
    ("navigating a project's chat", || {
        in_shop(View::Chat, Focus::Navigating)
    }),
    ("typing in a project's chat", || {
        in_shop(View::Chat, Focus::Typing)
    }),
    ("on a board's views", || {
        in_shop(View::Board, Focus::Navigating)
    }),
    ("among the places", || in_shop(View::Board, Focus::Places)),
    ("in the sidebar, on a project", || {
        wide(in_shop(View::Board, Focus::Navigating))
    }),
    ("in the sidebar, on + new project", || {
        on_new_project(wide(in_shop(View::Board, Focus::Navigating)))
    }),
    ("among the places, on + new project", || {
        on_new_project(in_shop(View::Board, Focus::Places))
    }),
    ("in the sidebar, on a bot, something waits", || {
        let mut app = wide(at_work());
        app.update(Msg::Runs(vec![run(7, "shop", RunStatus::Interrupted)]));
        app.put_keys(Focus::Navigating);
        app
    }),
    ("in what a bot works on", at_work),
    ("in a bot's work, on a run without a card", || {
        let mut app = at_work();
        app.update(Msg::Runs(vec![run(20, "all", RunStatus::Interrupted)]));
        app
    }),
    ("under a bot's work, a message", || {
        prompts::written(at_work(), "again")
    }),
    ("navigating the chat, its prompt hidden", || {
        hidden(on(Screen::Chat, Focus::Navigating))
    }),
    ("typing, the prompt hidden", || {
        let mut app = hidden(on(Screen::Chat, Focus::Navigating));
        type_text(&mut app, "hi");
        app
    }),
    ("in the board's cards, the prompt hidden", || {
        hidden(on_board())
    }),
    (
        "in the knowledge, the prompt hidden",
        || hidden(knowledge()),
    ),
    ("under the hidden board, a message", || {
        prompts::written(hidden(on_board()), "split it")
    }),
    ("under the hidden board, after a message", || {
        prompts::sent_from(hidden(on_board()))
    }),
    ("on the views of a project's files", || {
        let mut app = prompts::on_project_files();
        press(&mut app, KeyCode::Esc);
        app
    }),
    ("in a project's files", prompts::on_project_files),
    ("in a project's files, which can't be listed", || {
        use crate::tui::project_files::tests::{open, unlisted};
        let mut app = crate::tui::project::tests::forty();
        unlisted(&mut app, "the database is busy");
        open(&mut app);
        app
    }),
    ("under a project's files, a message", || {
        prompts::written(prompts::on_project_files(), "split it")
    }),
    ("in what a project is about", || {
        in_shop(View::About, Focus::Within)
    }),
    ("in the board's cards", || {
        let mut app = on_board();
        press(&mut app, KeyCode::Right);
        app
    }),
    ("in an open card", || {
        let mut app = on_board();
        press(&mut app, KeyCode::Enter);
        app
    }),
    ("in an open card with its activity", opened),
    ("in an open card, from its long text on", || {
        let mut app = crate::tui::card_page::tests::long_text();
        app.show_the_text();
        app
    }),
    ("confirming the runs a message on a card starts", || {
        let mut app = prompts::written(prompts::on_an_open_card(), "@qa check");
        crate::tui::keys::tests::confirm(&mut app, &["qa"]);
        app
    }),
    ("an ask on an open card", || {
        let mut app = prompts::on_an_open_card();
        show(&mut app, vec![ask(7, "#64", "ls", &["ls"])]);
        app
    }),
    ("in the knowledge", knowledge),
    ("in the runs", || runs(Part::Runs)),
    ("in the runs, a run of 40 steps", || {
        let mut app = runs(Part::Runs);
        let mut d = app.detail.clone().expect("its steps");
        let first = d.steps[0].clone();
        let numbered = |n| forge_proto::StepInfo { n, ..first.clone() };
        d.steps = (1..=40).map(numbered).collect();
        app.update(Msg::Run(Box::new(d)));
        app
    }),
    ("in the routines", || runs(Part::Overview)),
    ("in the log", || runs(Part::Log)),
    ("searching the log", || {
        let mut app = runs(Part::Log);
        press(&mut app, KeyCode::Char('f'));
        type_text(&mut app, "x");
        app
    }),
    ("in a bot's memory", memories),
    ("on the settings' secrets", on_secrets),
    ("on a secret set here", || {
        let mut app = on_secrets();
        press(&mut app, KeyCode::Down);
        app
    }),
    ("typing a secret's value", || {
        let mut app = on_secrets();
        press(&mut app, KeyCode::Char('s'));
        type_text(&mut app, "x");
        app
    }),
    ("a secret's value cut short", || {
        let mut app = on_secrets();
        press(&mut app, KeyCode::Char('s'));
        app.update(Msg::Disconnected);
        app
    }),
    ("in the settings", on_settings),
    ("in the settings, on the number of bots at once", || {
        let mut app = on_settings();
        select(&mut app, Setting::AtOnce);
        app
    }),
    ("typing how many bots work at once", || {
        let mut app = on_settings();
        select(&mut app, Setting::AtOnce);
        press(&mut app, KeyCode::Enter);
        app
    }),
    ("choosing factory models", || {
        let mut app = on_settings();
        app.settings.models.status = crate::tui::settings::models::Status::Ready(
            crate::tui::settings::models::Choice::Defaults,
        );
        app.open_models();
        app
    }),
    ("in the settings, on the prompt", || {
        let mut app = on_settings();
        select(&mut app, Setting::Prompt);
        app
    }),
    ("in the settings, on the prompt, hidden", || {
        let mut app = on_settings();
        select(&mut app, Setting::Prompt);
        press(&mut app, KeyCode::Enter);
        app
    }),
    ("in the settings, NO_COLOR set", || {
        let mut app = on_settings();
        app.settings.no_color = true;
        select(&mut app, Setting::Mouse);
        app
    }),
    ("in the settings, on a server that failed", || {
        on_factory_line(&Line::Server("github".into()))
    }),
    ("a permission ask", permission),
    ("a permission ask no rule can keep", || {
        card(vec![ask(7, "shop", "echo hi", &[])])
    }),
    ("a permission ask not yet seen", || {
        let mut app = with_bots();
        app.open("shop");
        app.update(Msg::Asks(vec![ask(
            7,
            "shop",
            "cargo test",
            &["cargo test"],
        )]));
        app.drawn(Instant::now());
        app
    }),
    ("a mention, its message in view", || mentioned(3, "m2")),
    ("a mention under a long chat", || mentioned(40, "m2")),
    ("a mention whose message isn't there", || mentioned(3, "m0")),
    ("a mention in a comment", || {
        card(vec![written_in(mention_ask(8), "#61", Some("m1"))])
    }),
    ("a mention from before", || card(vec![mention_ask(8)])),
    ("waiting, a mention selected", || {
        let mut app = mentioned(3, "m2");
        app.open_waiting();
        settle(&mut app);
        app
    }),
    ("waiting, a mention in a comment selected", || {
        let mut app = card(vec![written_in(mention_ask(8), "#61", Some("m1"))]);
        app.open_waiting();
        settle(&mut app);
        app
    }),
    ("waiting, a mention from before selected", || {
        let mut app = card(vec![mention_ask(8)]);
        app.open_waiting();
        settle(&mut app);
        app
    }),
    ("whether a card is done", done::asked),
    ("saying what's missing, empty", || done::saying("")),
    ("saying what's missing", || done::saying("the header")),
    ("saying what's missing under waiting", || {
        no::written(done::waiting(), "the header")
    }),
    ("saying no, empty", || no::written(permission(), "")),
    ("saying no", || {
        no::written(permission(), "use the test keys")
    }),
    ("saying no under waiting", || {
        no::written(no::on_waiting(), "use the test keys")
    }),
    ("saying no on a card", || {
        no::written(no::on_a_card(), "use the test keys")
    }),
    ("saying no, its ask gone", || {
        let mut app = no::written(permission(), "use the test keys");
        app.update(Msg::Asks(Vec::new()));
        app
    }),
    ("waiting, a finished card selected", done::waiting),
    ("a budget ask", || card(vec![budget_ask(5, "shop")])),
    ("a skill change", || card(vec![skill_change_ask(6)])),
    ("editing an ask's command", || {
        let mut app = permission();
        press(&mut app, KeyCode::Char('e'));
        app
    }),
    ("waiting, an ask selected", || {
        let mut app = with_bots();
        app.update(Msg::Asks(vec![ask(
            3,
            "shop",
            "cargo test",
            &["cargo test"],
        )]));
        app.open_waiting();
        settle(&mut app);
        app
    }),
    ("waiting, a run selected", || {
        let mut app = with_bots();
        app.update(Msg::Runs(vec![run(7, "all", RunStatus::Interrupted)]));
        app.open_waiting();
        settle(&mut app);
        app
    }),
    ("a template being fetched", || {
        let mut app = with_bots();
        type_text(&mut app, "/install /repo");
        press(&mut app, KeyCode::Enter);
        app
    }),
    ("a template's form", || installing(1)),
    ("a template's form, longer than the chat", || installing(20)),
    ("a template's form not yet seen", || {
        let mut app = installing(1);
        app.install.as_mut().unwrap().drawn = Some(Instant::now());
        app
    }),
    ("a template's form, picking a bot to narrow", || {
        let mut app = installing(3);
        press(&mut app, KeyCode::Char('p'));
        app
    }),
    ("no factory yet", asked),
    ("no factory yet, naming its folder", naming),
    ("no factory yet, being made", || {
        let mut app = naming();
        press(&mut app, KeyCode::Enter);
        app
    }),
    ("no factory yet, on the settings", || {
        let mut app = asked();
        app.show(Screen::Settings, Focus::Navigating);
        app
    }),
    ("no factory yet, around the screens", || {
        let mut app = asked();
        press(&mut app, KeyCode::Esc);
        app
    }),
    ("first launch, asking to read", asking),
    ("first launch, not yet seen", || {
        let mut app = asking();
        app.launch.as_mut().unwrap().drawn = Some(Instant::now());
        app
    }),
    ("first launch, your answer", answering),
    ("first launch, the bots", picking),
    ("a template's form, the keys in the sidebar", || {
        out_of_it(wide(installing(3)), Focus::Navigating)
    }),
    ("a template's form, the keys on the views", || {
        out_of_it(installing(3), Focus::Navigating)
    }),
    ("a template's form under the places", || {
        out_of_it(installing(3), Focus::Places)
    }),
    ("first launch, the keys in the sidebar", || {
        out_of_it(wide(asking()), Focus::Navigating)
    }),
    ("first launch, the keys on the views", || {
        out_of_it(asking(), Focus::Navigating)
    }),
    ("first launch under the places", || {
        out_of_it(picking(), Focus::Places)
    }),
    ("a template that can't be installed", || {
        let mut p = preview(1);
        p.refused = vec!["bot `bot-0` is also bots/bot-0".into()];
        shown(p)
    }),
];

/// `app`, its form on screen or covered, with the keys out of the page.
fn out_of_it(mut app: App, focus: Focus) -> App {
    app.put_keys(focus);
    app
}

/// `app` with the prompt hidden.
fn hidden(mut app: App) -> App {
    press(&mut app, KeyCode::BackTab);
    assert!(!app.prompt_shown());
    app
}

fn installing(bots: usize) -> App {
    shown(preview(bots))
}

/// Settings with the factory's parts listed, on `line`.
fn on_factory_line(line: &Line) -> App {
    let mut app = on_factory();
    select_line(&mut app, line);
    app
}
