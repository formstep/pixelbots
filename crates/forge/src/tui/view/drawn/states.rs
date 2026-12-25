//! States of a screen that only a person looking at the pages needs
//! (`pages`): a chat full of runs, a day of runs with one's steps, what a
//! bot remembers, the log, many projects and bots, and screens with
//! nothing on them yet.

use super::*;
use crate::tui::activity::tests::called;
use crate::tui::factory::Item;
use crate::tui::memory::tests::{listed, memory};
use crate::tui::routines::RoutineCall;
use crate::tui::view::factory::tests::{acme, on};
use crate::tui::view::routines::results::{UNREACHED, failed, fifteen, pause};
use crate::tui::view::tests::step;
use forge_proto::{
    BoardInfo, BotInfo, BotStatus, EventRecord, RunDetail, RunSummary, StepKind, StepStatus,
    Visibility,
};

/// What `author` wrote in #all, a bot in run `run`.
fn say(app: &mut App, seq: i64, (author, kind): (&str, &str), run: Option<&str>, text: &str) {
    let mut said = message(seq, "all", author, kind, text);
    said.run_id = run.map(Into::into);
    app.update(posted(seq, &said));
}

/// developer's run, done in four messages with what it did between them,
/// one step of it failed; a command of yours; and qa's run, at work.
fn ran() -> App {
    let mut app = app();
    app.update(Msg::Board(BoardMsg::Loaded(board())));
    let mut qas = run(2, "all", RunStatus::Running);
    qas.bot = "qa".into();
    app.update(Msg::Runs(vec![qas, run(1, "all", RunStatus::Completed)]));
    let (you, developer) = (("you", "you"), ("developer", "bot"));
    let (r1, r2) = (Some("r1"), Some("r2"));
    say(
        &mut app,
        1,
        you,
        None,
        "The checkout test is flaky, see #61.",
    );
    let told = [
        (10, "I'll run the tests first to see what fails."),
        (
            20,
            "The retry reads the clock twice. Fixing `retry` and its test.",
        ),
        (
            30,
            "One test still waits for the timer. I'll give it a fixed clock.",
        ),
        (
            40,
            "Fixed. `retry` takes the clock as an argument, and the test passes a hundred \
             times in a row. It's in #61.",
        ),
    ];
    for (seq, text) in told {
        say(&mut app, seq, developer, r1, text);
    }
    let mut failed = call("r1", "run_command", "cargo test --workspace");
    failed.status = StepStatus::Failed;
    app.update(Msg::Activity(vec![
        event(101, 11, &failed),
        called(102, 12, "r1", "read_file", "src/checkout/retry.rs"),
        called(103, 13, "r1", "read_file", "tests/checkout.rs"),
        called(104, 21, "r1", "edit_file", "src/checkout/retry.rs"),
        called(105, 22, "r1", "run_command", "cargo test checkout"),
        called(106, 31, "r1", "edit_file", "tests/checkout.rs"),
        called(107, 32, "r1", "run_command", "cargo test checkout"),
        called(108, 33, "r1", "comment_on_card", "#61"),
        called(109, 61, "r2", "run_command", "cargo test retry_late"),
    ]));
    let mut shell = message(
        50,
        "all",
        "you",
        "shell",
        "$ git log --oneline -1\n1a2b3c4 fix(checkout): the retry takes a clock\n[exit code 0]",
    );
    shell.visibility = Visibility::Humans;
    app.update(posted(50, &shell));
    say(
        &mut app,
        55,
        you,
        None,
        "Nice. @qa can you check it on the slow machine?",
    );
    say(&mut app, 60, ("qa", "bot"), r2, "On it.");
    app
}

/// A day's runs in each state one can end in, the first one's steps loaded.
fn day_of_runs() -> App {
    let mut app = app();
    let of = |number, bot: &str, channel: &str, status, error: Option<&str>| RunSummary {
        bot: bot.into(),
        project: "shop".into(),
        error: error.map(Into::into),
        tokens_in: 120_400,
        tokens_out: 6_120,
        ..run(number, channel, status)
    };
    let mut tainted = of(
        41,
        "developer",
        "all",
        RunStatus::Failed,
        Some("cargo test exited 101"),
    );
    tainted.tainted = true;
    tainted.taint_sources = vec!["a web page".into()];
    tainted.card = Some(61);
    app.update(Msg::Runs(vec![
        tainted.clone(),
        of(40, "qa", "all", RunStatus::Running, None),
        of(39, "reviewer", "@reviewer", RunStatus::Interrupted, None),
        of(38, "developer", "@developer", RunStatus::Waiting, None),
        of(37, "developer", "all", RunStatus::Completed, None),
        of(36, "lead", "all", RunStatus::Cancelled, None),
    ]));
    app.open_part(Part::Runs);
    let does = [
        ("run_command", "cargo test --workspace", StepStatus::Failed),
        ("read_file", "src/checkout/retry.rs", StepStatus::Finished),
        ("edit_file", "src/checkout/retry.rs", StepStatus::Finished),
        (
            "web_fetch",
            "https://docs.rs/tokio/time",
            StepStatus::Finished,
        ),
        (
            "run_command",
            "git push origin fix/retry",
            StepStatus::Unknown,
        ),
        ("run_command", "cargo test checkout", StepStatus::Failed),
    ];
    let mut steps = vec![step(
        1,
        StepKind::ModelCall,
        None,
        "Claude Code (sonnet)",
        StepStatus::Finished,
    )];
    steps.extend(does.iter().zip(2..).map(|((tool, on, status), n)| {
        let what = format!("{tool} {on}");
        step(n, StepKind::ToolCall, Some(tool), &what, *status)
    }));
    app.update(Msg::Run(Box::new(RunDetail {
        run: tainted,
        steps,
        config_snapshot: "a1c4e02".into(),
        workspace: Some("/code/shop".into()),
        said: None,
    })));
    app
}

/// The log with a run's events.
fn logged() -> App {
    let mut app = day_of_runs();
    app.show_part(Part::Log);
    let about = serde_json::json!({
        "bot": "developer", "channel": "all", "author": "developer", "text": "On it.",
        "requested_by": "developer", "kind": "permission", "status": "allowed",
        "source": "a web page", "error": "cargo test exited 101", "path": "src/retry.rs",
    });
    let kinds = [
        ("message.posted", "channel:all"),
        ("run.queued", "run:41"),
        ("run.started", "run:41"),
        ("approval.requested", "approval:7"),
        ("approval.allowed", "approval:7"),
        ("file.written", "run:41"),
        ("run.tainted", "run:41"),
        ("run.failed", "run:41"),
    ];
    let events = kinds
        .iter()
        .zip(1..)
        .map(|((kind, subject), seq)| EventRecord {
            seq,
            factory: "acme".into(),
            ts_ms: seq,
            kind: (*kind).into(),
            subject: (*subject).into(),
            data: about.clone(),
        });
    app.update(Msg::Log {
        search: String::new(),
        events: events.collect(),
    });
    press(&mut app, KeyCode::Up);
    app
}

/// What developer remembers, the selected one saved after its run read
/// something untrusted.
fn remembered() -> App {
    let mut app = app();
    app.open_memory("developer");
    app.update(listed(vec![
        memory(1, "Seed the test database first.\nThe suite assumes it."),
        memory(
            2,
            "Port 8080 is the staging proxy, so a local server needs another one.",
        ),
        memory(3, "The export endpoint streams rows; never collect them."),
    ]));
    press(&mut app, KeyCode::Down);
    app
}

/// 12 projects and 30 bots, more than a sidebar holds, some at work.
fn many() -> App {
    let mut app = crowded();
    let bot = |n: u64| BotInfo {
        id: format!("bot-{n}"),
        name: format!("bot-{n}"),
        description: String::new(),
        status: match n {
            9 | 21 => BotStatus::Running,
            22 => BotStatus::Queued,
            _ => BotStatus::Idle,
        },
        run: matches!(n, 9 | 21 | 22).then_some(n),
        card: None,
        notes: 0,
    };
    app.update(Msg::Bots((1..=30).map(bot).collect()));
    say(
        &mut app,
        1,
        ("you", "you"),
        None,
        "Who can take the export endpoint?",
    );
    app
}

/// The factory page with run `number` picked and its steps read.
fn read(number: u64) -> App {
    let mut app = on(&Item::Run(number), (164, 44));
    let run = app.run_numbered(number).expect("listed").clone();
    let does = [
        (
            StepKind::ModelCall,
            None,
            "Claude Code (sonnet)",
            StepStatus::Finished,
        ),
        (
            StepKind::ToolCall,
            Some("read_file"),
            "read_file src/export.rs",
            StepStatus::Finished,
        ),
        (
            StepKind::ToolCall,
            Some("edit_file"),
            "edit_file src/export.rs",
            StepStatus::Finished,
        ),
        (
            StepKind::ToolCall,
            Some("run_command"),
            "run_command cargo test",
            StepStatus::Failed,
        ),
    ];
    let steps = does.into_iter().zip(1..);
    let steps = steps.map(|((kind, tool, what, status), n)| step(n, kind, tool, what, status));
    let steps = steps.collect();
    let said = run.said.clone();
    let read = RunDetail {
        run,
        steps,
        config_snapshot: "a1c4e02".into(),
        workspace: Some("/shop".into()),
        said,
    };
    app.update(Msg::Run(Box::new(read)));
    app
}

/// The factory page with each kind of line picked, as it opens, and one
/// just made.
pub(super) fn factory() -> Vec<(&'static str, App)> {
    let big = (164, 44);
    let routine = || Item::Routine("review-on-commit".into());
    let mut opened = on(&routine(), (80, 24));
    press(&mut opened, KeyCode::Enter);
    let mut refused = on(&routine(), big);
    failed(
        &mut refused,
        RoutineCall::SwitchOff("review-on-commit".into()),
        UNREACHED,
    );
    let mut paused = on(&routine(), big);
    pause(&mut paused);
    let mut new = super::prompts::with_lead(app());
    new.open_part(Part::Overview);
    vec![
        ("factory", acme()),
        ("factory-failed", read(150)),
        ("factory-working", read(152)),
        ("factory-asking", read(151)),
        ("factory-done", read(153)),
        (
            "factory-next",
            on(&Item::Routine("nightly-e2e".into()), big),
        ),
        ("factory-bots", on(&Item::Page(Part::Bots), big)),
        ("factory-routines", on(&Item::Page(Part::Routines), big)),
        (
            "factory-connections",
            on(&Item::Page(Part::Connections), big),
        ),
        ("factory-bot", on(&Item::Bot("developer".into()), big)),
        ("factory-routine", on(&routine(), big)),
        ("factory-opened", opened),
        ("factory-refused", refused),
        ("factory-paused", paused),
        ("factory-runs", on(&Item::Page(Part::Runs), big)),
        (
            "factory-connection",
            on(&Item::Connection("sentry".into()), big),
        ),
        ("factory-usage", on(&Item::Usage, big)),
        ("factory-new", new),
        ("factory-many", fifteen(big, 15)),
    ]
}

/// More asks than Waiting has rows for.
fn long_waiting() -> App {
    let mut app = worked();
    let asks = (1..=14).map(|id| {
        let mut asked = if id % 3 == 0 {
            file_ask()
        } else {
            command_ask()
        };
        asked.id = id;
        asked
    });
    app.update(Msg::Asks(asks.collect()));
    app.open_waiting();
    settle(&mut app);
    app
}

/// `screen` before there's anything on it.
fn empty(screen: Screen, loaded: Msg) -> App {
    let mut app = super::prompts::with_lead(app());
    app.update(Msg::Runs(Vec::new()));
    app.show(screen, Focus::Within);
    app.update(loaded);
    app
}

/// Each of them by its page's name.
pub(super) fn states() -> Vec<(&'static str, App)> {
    let board = BoardInfo {
        project: "shop".into(),
        columns: crate::tui::board::tests::five(),
        cards: Vec::new(),
    };
    let mut detailed = ran();
    detailed.switch_details();
    let mut opened = ran();
    opened.folds.switch("r1");
    let mut nothing_waits = app();
    nothing_waits.open_waiting();
    vec![
        ("chat-runs", ran()),
        ("chat-runs-details", detailed),
        ("chat-runs-opened", opened),
        ("chat-crowded", many()),
        ("runs-day", day_of_runs()),
        ("runs-log", logged()),
        ("memory", remembered()),
        ("waiting-many", long_waiting()),
        ("waiting-empty", nothing_waits),
        (
            "board-empty",
            empty(Screen::Board, Msg::Board(BoardMsg::Loaded(board))),
        ),
        (
            "files-empty",
            empty(Screen::Files, Msg::Files(FilesMsg::Listed(Vec::new()))),
        ),
        ("runs-empty", empty(Screen::Factory, Msg::Runs(Vec::new()))),
    ]
}
