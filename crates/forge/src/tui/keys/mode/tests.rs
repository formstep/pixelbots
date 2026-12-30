//! The footer never names a key that does nothing: for an app in each
//! mode, every key a hint names is pressed on a fresh copy, and it
//! must ask forged for something or change what the app holds. The same
//! apps, drawn at 80×24, show those keys and fit, with color or without.

use super::KeyMode;
use crate::tui::app::{App, ComposerMode, Focus, Msg, Part, Screen};
use crate::tui::completion::What;
use crate::tui::first_launch::tests::{answering, asking, picking};
use crate::tui::install::tests::{preview, shown};
use crate::tui::keys::asks::tests::{
    ask, budget_ask, mention_ask, settle, show, skill_change_ask, written_in,
};
use crate::tui::keys::hint::Hint;
use crate::tui::keys::hints;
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
use crate::tui::view::tests::screen;
use crate::tui::work::tests::at_work;
use forge_proto::RunStatus;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::time::Instant;

/// The keys a hint names. `↑/↓` and its kind name two keys, either of
/// which acts (one may be at an end); `1–4` names keys that each act.
pub(super) fn keys(hint: &str) -> (Vec<KeyEvent>, bool) {
    let plain = |code| KeyEvent::new(code, KeyModifiers::NONE);
    let either = |a, b| (vec![plain(a), plain(b)], false);
    match hint {
        _ if hint.contains(", ") => {
            let all = hint.split(", ").flat_map(|key| keys(key).0);
            (all.collect(), true)
        }
        "↑/↓" => either(KeyCode::Up, KeyCode::Down),
        "←/→" => either(KeyCode::Left, KeyCode::Right),
        "pgup/pgdn" => either(KeyCode::PageUp, KeyCode::PageDown),
        "↓" => (vec![plain(KeyCode::Down)], true),
        "⏎" => (vec![plain(KeyCode::Enter)], true),
        "esc" => (vec![plain(KeyCode::Esc)], true),
        "tab" => (vec![plain(KeyCode::Tab)], true),
        "alt+⏎" => (vec![KeyEvent::new(KeyCode::Enter, KeyModifiers::ALT)], true),
        "↑" => (vec![plain(KeyCode::Up)], true),
        "⇧tab" => (vec![plain(KeyCode::BackTab)], true),
        "space" => (vec![plain(KeyCode::Char(' '))], true),
        "any other key" => (vec![plain(KeyCode::Char('x'))], true),
        // A command: `/` starts it.
        _ if hint.starts_with('/') => (vec![plain(KeyCode::Char('/'))], true),
        _ if hint.starts_with('^') => {
            let c = hint.chars().nth(1).expect("a letter after ^");
            (
                vec![KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL)],
                true,
            )
        }
        _ if hint.contains('–') => {
            let (from, to) = hint.split_once('–').expect("a range");
            let (from, to): (u8, u8) = (from.parse().unwrap(), to.parse().unwrap());
            let digits = (from..=to).map(|d| plain(KeyCode::Char(char::from(b'0' + d))));
            (digits.collect(), true)
        }
        _ => {
            let mut chars = hint.chars();
            let c = chars.next().expect("a key");
            assert!(chars.next().is_none(), "a key the test can't press: {hint}");
            (vec![plain(KeyCode::Char(c))], true)
        }
    }
}

/// Whether `key` does something to the app `fixture` makes.
pub(super) fn acts(fixture: fn() -> App, key: KeyEvent) -> bool {
    let mut app = fixture();
    let before = format!("{app:?}");
    let effects = app.key(key);
    !effects.is_empty() || format!("{app:?}") != before
}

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
    ("in the settings", on_settings),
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
    ("in the settings, on a routine", || {
        on_factory_line(&Line::Routine("review-on-commit".into()))
    }),
    ("in the settings, on one off after failing", || {
        on_factory_line(&Line::Routine("heal-incident".into()))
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

/// Hints that name a key which, in that state, does nothing yet: `⏎`
/// says what it will do once you've written something, or a name that
/// is somebody's, a card just drawn what its arrows do a moment later, and a
/// column with one card what they do in the next, so the footer doesn't
/// jump.
const SAID_AHEAD: &[(&str, &str)] = &[
    ("in the board's cards", "↑/↓"),
    ("typing, empty", "⏎"),
    ("typing in a project's chat", "⏎"),
    ("under the board, empty", "⏎"),
    ("under the board, refused", "⏎"),
    ("saying what's missing, empty", "⏎"),
    ("a permission ask not yet seen", "↑/↓"),
];

#[test]
fn every_key_the_footer_names_does_something() {
    let mut idle = Vec::new();
    for (name, fixture) in FIXTURES {
        for Hint { key, does, .. } in hints::hints(&fixture()) {
            if SAID_AHEAD.contains(&(*name, key.as_ref())) {
                continue;
            }
            let (presses, each) = keys(&key);
            let acted: Vec<bool> = presses.iter().map(|k| acts(*fixture, *k)).collect();
            let ok = if each {
                acted.iter().all(|a| *a)
            } else {
                acted.iter().any(|a| *a)
            };
            if !ok {
                idle.push(format!("{name}: {key} {does}"));
            }
        }
    }
    assert!(
        idle.is_empty(),
        "hinted keys that do nothing:\n{}",
        idle.join("\n")
    );
}

/// Wherever the arrows go through a list or a text, `home` and `end` go to
/// its ends: as far as the arrows get, held.
#[test]
fn home_and_end_go_as_far_as_the_arrows_do() {
    let mut wrong = Vec::new();
    for (name, fixture) in FIXTURES {
        // A project's files have a text beside the list, and it's that they
        // go through.
        let mode = fixture().key_mode();
        if !matches!(mode, KeyMode::Within(screen) if screen != Screen::ProjectFiles) {
            continue;
        }
        // Down first, so that the way up has something to go through.
        let ends = [(KeyCode::Down, KeyCode::End), (KeyCode::Up, KeyCode::Home)];
        let (mut held, mut at_once) = (fixture(), fixture());
        for (arrow, end) in ends {
            for _ in 0..200 {
                press(&mut held, arrow);
            }
            press(&mut at_once, end);
            let [far, there] = [&held, &at_once].map(|app| screen(app, 80, 24));
            if far != there {
                wrong.push(format!("{name}, {end:?}:\n{far}\n{there}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Asks, forms and what's being filled in a list have `⇧tab` for
/// themselves or leave it alone. A card or a form that has just come
/// lets the keys through for a moment, to where you were typing.
#[test]
fn shift_tab_hides_the_prompt_wherever_it_isnt_taken() {
    for (name, fixture) in FIXTURES {
        let mut app = fixture();
        let taken = matches!(
            app.key_mode(),
            KeyMode::Card { settled: true, .. }
                | KeyMode::Install { settled: true }
                | KeyMode::Launch { settled: true }
                | KeyMode::Warning
                | KeyMode::Form
                | KeyMode::ModelSettings
                | KeyMode::NewFactory
                | KeyMode::AskEdit(_)
                | KeyMode::SayingNo(_)
                | KeyMode::Completing(_)
                | KeyMode::Entering(_)
        );
        // An ask on a card's page takes the letters only.
        let on_a_page = app.card().is_some() && matches!(app.focus_mode(), KeyMode::Within(_));
        let before = (app.prompt_off, app.prompt_shown());
        // As a terminal sends it.
        app.key(KeyEvent::new(KeyCode::BackTab, KeyModifiers::SHIFT));
        let after = (app.prompt_off, app.prompt_shown());
        let hides = (!taken || on_a_page) && app.has_prompt();
        assert_eq!(after != before, hides, "{name}");
    }
}

/// Whether a drawn footer row shows `hints` as spec §17.1 has it: the
/// first (how to move) always, then some of the rest in their order,
/// nothing else, and then the service's state.
fn footer_shows(row: &str, hints: &[String]) -> Result<(), String> {
    let Some(first) = hints.first() else {
        return Ok(());
    };
    let mut rest = row.strip_prefix("   ").ok_or("no margin before the keys")?;
    rest = rest
        .strip_prefix(first.as_str())
        .ok_or_else(|| format!("doesn't start with {first}"))?;
    for hint in &hints[1..] {
        if let Some(after) = rest.strip_prefix(&format!("   {hint}")) {
            rest = after;
        }
    }
    match rest.trim_start().chars().next() {
        Some('●' | '○' | '×') => Ok(()),
        _ => Err("something not a key valid here before the state".into()),
    }
}

/// Spec §20 criterion 17: every screen, form and overlay above, with a
/// message too long for one line in the lead's chat, drawn at 80×24 in
/// color and with color off. No row is wider than the terminal, the footer shows
/// the keys valid there with how to move first, and with color off no
/// cell has a color.
#[test]
fn every_mode_fits_80_by_24_and_draws_no_color_when_color_is_off() {
    use crate::tui::app::tests::{message, posted};
    use crate::tui::theme::Theme;
    use crate::tui::view::tests::{buffer, flat};
    use forge::columns::wide;
    use ratatui::style::Color;

    let (width, height) = (80, 24);
    let long = "The export now streams rows as it reads them, so a shop with \
                    a million orders gets its CSV without waiting; see \
                    crates/shop/src/orders/export/streaming_writer_for_large_tables.rs";
    let mut wrong = Vec::new();
    // Each as made, then with its screen's details switched.
    let apps = FIXTURES.iter().flat_map(|(name, fixture)| {
        let mut switched = fixture();
        switched.switch_details();
        [(*name, fixture()), (*name, switched)]
    });
    for (name, mut app) in apps {
        let details = if app.details.shown() {
            "details on"
        } else {
            "details off"
        };
        app.update(posted(90, &message(90, "all", "developer", "bot", long)));
        let footer: Vec<String> = hints::hints(&app)
            .iter()
            .map(|hint| format!("{} {}", hint.key, hint.does))
            .collect();
        for (theme, colors) in [(Theme::color(), "color"), (Theme::plain(), "NO_COLOR")] {
            let drawn = buffer(&app, &theme, width, height);
            let rows: Vec<String> = drawn
                .content()
                .chunks(usize::from(width))
                .map(|row| row.iter().map(ratatui::buffer::Cell::symbol).collect())
                .collect();
            let at = format!("{name}, {details}, {colors}");
            if name == "typing, empty" && !flat(&rows.join("\n")).contains("export/streaming") {
                wrong.push(format!("{at}: the message isn't shown"));
            }
            for row in rows.iter().filter(|r| wide(r) > usize::from(width)) {
                wrong.push(format!("{at}: a row {} wide: {row}", wide(row)));
            }
            let last = rows.last().expect("24 rows");
            if let Err(why) = footer_shows(last, &footer) {
                wrong.push(format!("{at}: {why}: {last}"));
            }
            let colored = drawn
                .content()
                .iter()
                .any(|c| c.fg != Color::Reset || c.bg != Color::Reset);
            if colors == "NO_COLOR" && colored {
                wrong.push(format!("{at}: a cell has a color"));
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "at {width}×{height}:\n{}",
        wrong.join("\n")
    );
}

#[test]
fn where_letters_are_text_or_an_answer_slash_and_bang_are_too() {
    let fixtures = [
        "a form, writing",
        "searching the log",
        "deleting a memory",
        "typing a secret's value",
        "deleting a secret",
        "disconnecting a server",
        "editing an ask's command",
        "saying no, empty",
        "saying what's missing, empty",
        "a permission ask",
        "no factory yet",
        "first launch, your answer",
    ];
    for (name, fixture) in FIXTURES.iter().filter(|(n, _)| fixtures.contains(n)) {
        for c in ['/', '!'] {
            let mut app = fixture();
            let screen = app.screen;
            press(&mut app, KeyCode::Char(c));
            let opened = match c {
                '/' => app.completion().is_some(),
                _ => app.composer_mode() == ComposerMode::Shell,
            };
            // A focused card lets `/` by (spec §17.3): it answers nothing.
            let passes = *name == "a permission ask" && c == '/';
            assert_eq!(opened, passes, "{name}: {c}");
            if !passes {
                assert_eq!(app.screen, screen, "{name}: {c}");
            }
        }
    }
}

#[test]
fn the_fixtures_cover_every_mode() {
    let modes: Vec<KeyMode> = FIXTURES.iter().map(|(_, f)| f().key_mode()).collect();
    let has = |want: fn(&KeyMode) -> bool| modes.iter().any(want);
    assert!(has(|m| matches!(m, KeyMode::AskEdit(_))));
    assert!(has(|m| matches!(m, KeyMode::SayingNo(_))));
    assert!(has(|m| matches!(m, KeyMode::Card { settled: true, .. })));
    assert!(has(|m| matches!(m, KeyMode::Card { settled: false, .. })));
    assert!(has(|m| *m == KeyMode::Warning));
    assert!(has(|m| *m == KeyMode::Form));
    assert!(has(|m| *m == KeyMode::ModelSettings));
    assert!(has(|m| *m == KeyMode::NewFactory));
    assert!(has(|m| matches!(m, KeyMode::Launch { settled: true })));
    assert!(has(|m| matches!(m, KeyMode::Launch { settled: false })));
    assert!(has(|m| matches!(m, KeyMode::Completing(What::Commands))));
    assert!(has(|m| *m == KeyMode::Typing(ComposerMode::Empty)));
    assert!(has(|m| *m == KeyMode::Typing(ComposerMode::Message)));
    assert!(has(|m| *m == KeyMode::Typing(ComposerMode::Shell)));
    for screen in [Screen::Chat, Screen::Project, Screen::Work] {
        assert!(modes.contains(&KeyMode::Navigating(screen)), "{screen:?}");
    }
    for screen in [
        Screen::Work,
        Screen::Project,
        Screen::Card,
        Screen::ProjectFiles,
        Screen::About,
        Screen::Knowledge,
        Screen::Factory,
        Screen::Settings,
        Screen::Waiting,
        Screen::Memory,
    ] {
        assert!(modes.contains(&KeyMode::Within(screen)), "{screen:?}");
    }
    for screen in [Screen::Factory, Screen::Settings] {
        assert!(modes.contains(&KeyMode::Entering(screen)), "{screen:?}");
    }
}
