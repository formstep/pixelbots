//! The app's tests: what each message and event does to its state.

use super::*;
use crate::replies::tests::Got::{self, Note, Piece, Stored};
use crate::replies::tests::{every_review_10, piece, reply};
use crate::tui::messages::{Author, Page};
use forge::text::clean;
use serde_json::json;

pub fn message(seq: i64, channel: &str, author: &str, kind: &str, text: &str) -> MessageInfo {
    MessageInfo {
        seq,
        id: format!("m{seq}"),
        channel: channel.into(),
        author: author.into(),
        author_kind: kind.into(),
        text: text.into(),
        ts_ms: seq,
        run_id: (kind == "bot").then(|| "run-1".to_string()),
        reply: None,
        visibility: forge_proto::Visibility::All,
        approval: None,
    }
}

pub fn posted(seq: i64, m: &MessageInfo) -> Msg {
    Msg::Event(EventRecord {
        seq,
        factory: "acme".into(),
        ts_ms: seq,
        kind: "message.posted".into(),
        subject: format!("channel:{}", m.channel),
        data: serde_json::to_value(m).unwrap(),
    })
}

/// A piece of run #1's first reply.
pub fn delta(text: &str) -> Msg {
    Msg::Delta(piece("run-1", 0, text))
}

/// What the replies being written in the open channel show.
fn writing(app: &App) -> Vec<&str> {
    app.streams_here().map(Stream::text).collect()
}

/// The bots' replies stored in the open channel.
fn stored_replies(app: &App) -> Vec<&str> {
    app.entries()
        .iter()
        .filter(|e| e.kind == Author::Bot)
        .map(|e| e.text.as_str())
        .collect()
}

/// Take `got` in, as the runtime hands it over; messages are posted
/// after `seq`.
fn take(app: &mut App, got: &[Got<'_>], seq: &mut i64) {
    for g in got {
        match *g {
            Piece(run, number, text) => app.update(Msg::Delta(piece(run, number, text))),
            Stored(run, number, text) => {
                *seq += 1;
                app.update(posted(*seq, &reply(run, Some(number), text)))
            }
            Note(text) => app.update(Msg::Note(text.into())),
        };
    }
}

/// forged that won't serve a factory here isn't an outage, and says why
/// once, however often the runtime tries.
#[test]
fn a_refusal_is_said_once_and_connecting_ends_it() {
    let mut app = App::default();
    for why in ["several factories", "several factories", "no factory `x`"] {
        app.update(Msg::Refused(why.into()));
    }
    let shown: Vec<&str> = app.entries().iter().map(|e| e.text.as_str()).collect();
    assert_eq!(shown, ["forge: several factories", "forge: no factory `x`"]);

    app.update(Msg::Connected {
        daemon: "0.1.0".into(),
        factory: "acme".into(),
    });
    assert!(matches!(app.connection, Connection::Connected { .. }));
}

#[test]
fn connecting_loads_everything_and_drops_stale_streams() {
    let mut app = App::default();
    app.update(delta("half a"));
    let effects = app.update(Msg::Connected {
        daemon: "0.1.0".into(),
        factory: "acme".into(),
    });
    assert!(writing(&app).is_empty());
    assert_eq!(
        effects,
        [
            Effect::Request(Request::LoadChannels),
            Effect::Request(Request::LoadBots),
            Effect::Request(Request::LoadRuns),
            Effect::Request(Request::LoadAsks),
            Effect::Request(Request::LoadHistory("all".into())),
            Effect::Request(Request::LoadProject),
            Effect::Request(Request::LoadMe),
            Effect::Request(Request::LoadShellFolder),
            Effect::Request(Request::LoadActivity),
            Effect::Request(Request::Board(BoardCall::Load(None))),
            Effect::Request(Request::Board(BoardCall::Boards)),
            Effect::Request(Request::Board(BoardCall::Workflows))
        ]
    );
}

#[test]
fn a_streamed_reply_becomes_its_message() {
    let mut app = App::default();
    app.update(delta("Hel"));
    app.update(delta("lo\u{1b}[2J"));
    assert_eq!(writing(&app), ["Hello"], "escape sequences are removed");

    app.update(posted(5, &reply("run-1", Some(0), "Hello")));
    assert!(writing(&app).is_empty());
    assert_eq!(app.entries()[0].text, "Hello");
    assert_eq!(app.last_seq, 5);
}

/// The stored reply can come before its last pieces, and a run posts
/// reply after reply: the late pieces open no second "writing" reply, and
/// the next reply's pieces stream.
#[test]
fn late_pieces_of_a_stored_reply_dont_stream_again() {
    let mut app = App::default();
    let mut seq = 0;
    take(
        &mut app,
        &[
            Piece("run-1", 0, "Hel"),
            Stored("run-1", 0, "Hello"),
            Piece("run-1", 0, "lo"),
        ],
        &mut seq,
    );
    assert!(writing(&app).is_empty(), "{:?}", writing(&app));
    take(&mut app, &[Piece("run-1", 1, "Next")], &mut seq);
    assert_eq!(writing(&app), ["Next"]);
}

/// Review 10's sequences: however a reply's pieces and its message come,
/// it ends as one message, and no "writing" reply stays behind.
#[test]
fn every_reply_ends_as_one_message_and_nothing_stays_writing() {
    for (name, got) in every_review_10() {
        let mut app = App::default();
        take(&mut app, got, &mut 0);
        assert!(writing(&app).is_empty(), "{name}: {:?}", writing(&app));
        let stored: Vec<String> = got
            .iter()
            .filter_map(|g| match g {
                Stored(_, _, text) => Some(clean(text)),
                _ => None,
            })
            .collect();
        assert_eq!(stored_replies(&app), stored, "{name}");
    }
}

#[test]
fn a_later_replys_pieces_write_a_reply_of_their_own() {
    let mut app = App::default();
    let mut seq = 0;
    take(
        &mut app,
        &[Piece("run-1", 0, "one"), Piece("run-1", 1, "two")],
        &mut seq,
    );
    assert_eq!(writing(&app), ["one", "two"]);
    take(&mut app, &[Stored("run-1", 0, "one")], &mut seq);
    assert_eq!(writing(&app), ["two"]);
}

#[test]
fn whitespace_writes_no_reply_until_text_follows() {
    let mut app = App::default();
    let mut seq = 0;
    take(&mut app, &[Piece("run-1", 0, "\n\n")], &mut seq);
    assert!(
        writing(&app).is_empty(),
        "a reply of whitespace isn't stored"
    );
    take(&mut app, &[Piece("run-1", 1, "\nDone")], &mut seq);
    assert_eq!(writing(&app), ["Done"]);
    take(
        &mut app,
        &[Stored("run-1", 1, "Done."), Piece("run-1", 0, "\n")],
        &mut seq,
    );
    assert!(writing(&app).is_empty());
}

#[test]
fn an_escape_sequence_split_across_pieces_shows_nothing_of_it() {
    let mut app = App::default();
    take(&mut app, &[Piece("run-1", 0, "a\u{1b}[3")], &mut 0);
    assert_eq!(writing(&app), ["a"]);
    take(&mut app, &[Piece("run-1", 0, "1mb")], &mut 0);
    assert_eq!(writing(&app), ["ab"]);
}

/// A forged from before replies were numbered streams every piece as
/// reply 0: its message ends the run's reply, and the next pieces write
/// the next.
#[test]
fn a_reply_without_a_number_ends_its_runs_writing() {
    let mut app = App::default();
    app.update(delta("Hel"));
    app.update(posted(2, &message(2, "all", "developer", "bot", "Hello")));
    assert!(writing(&app).is_empty());
    app.update(delta("Next"));
    assert_eq!(writing(&app), ["Next"]);
}

#[test]
fn history_and_events_never_show_a_message_twice() {
    let mut app = App::default();
    let m = message(1, "all", "you", "you", "hi");
    app.update(posted(1, &m));
    app.update(Msg::History {
        channel: "all".into(),
        page: Page::new(vec![m]),
    });
    assert_eq!(app.entries().len(), 1);
}

/// The event forged appends when run #1 (`run-1`) becomes `status`.
fn run_changed(seq: i64, status: RunStatus) -> Msg {
    let run = RunChanged {
        run: 1,
        id: "run-1".into(),
        bot: "developer".into(),
        channel: "all".into(),
        status,
        wait_reason: None,
        authorization: "you_confirmed".into(),
        error: None,
        card: None,
        unknown_steps: Vec::new(),
    };
    Msg::Event(EventRecord {
        seq,
        factory: "acme".into(),
        ts_ms: seq,
        kind: format!("run.{status}"),
        subject: "run:1".into(),
        data: serde_json::to_value(run).unwrap(),
    })
}

#[test]
fn run_events_refresh_bots_and_runs_and_end_streams() {
    let reload = [
        Effect::Request(Request::LoadBots),
        Effect::Request(Request::LoadRuns),
    ];
    let mut app = App::default();
    app.update(delta("partial"));
    assert_eq!(app.update(run_changed(8, RunStatus::Running)), reload);
    let granted = Msg::Event(EventRecord {
        seq: 9,
        factory: "acme".into(),
        ts_ms: 9,
        kind: "run.granted".into(),
        subject: "run:1".into(),
        data: json!({ "run_id": "run-1", "grant": "{}" }),
    });
    assert_eq!(app.update(granted), reload);
    assert_eq!(writing(&app), ["partial"], "still being written");
    assert_eq!(app.update(run_changed(10, RunStatus::Interrupted)), reload);
    assert!(writing(&app).is_empty());
}

#[test]
fn the_runs_screen_loads_the_selected_runs_steps_and_drops_another_runs() {
    use crate::tui::keys::tests::run;
    let detail = |r: &RunSummary| {
        Msg::Run(Box::new(RunDetail {
            run: r.clone(),
            steps: Vec::new(),
            config_snapshot: String::new(),
            workspace: None,
            said: None,
        }))
    };
    let (first, second) = (
        run(2, "all", RunStatus::Running),
        run(1, "all", RunStatus::Completed),
    );
    let mut app = App::default();
    let listed = Msg::Runs(vec![first.clone(), second.clone()]);
    assert!(app.update(listed.clone()).is_empty(), "not while in chat");
    app.open_part(Part::Runs);
    let load = |n| vec![Effect::Request(Request::LoadRun(n))];
    assert_eq!(app.update(listed), load(2));
    app.update(detail(&second));
    assert!(app.detail.is_none(), "run #1 isn't the selected one");
    app.update(detail(&first));
    assert_eq!(app.detail.as_ref().map(|d| d.run.number), Some(2));

    // A step of the selected run reloads it; another run's doesn't.
    let step = |run: u64| {
        let called = ToolCalled {
            run,
            ..crate::tui::activity::tests::call("r", "run_command", "ls")
        };
        Msg::Event(crate::tui::activity::tests::event(9, 9, &called))
    };
    assert_eq!(app.update(step(2)), load(2));
    assert!(app.update(step(1)).is_empty());

    app.run_cursor = 1;
    assert_eq!(app.load_detail(), load(1));
    assert!(
        app.detail.is_none(),
        "run #2's steps never show under run #1"
    );
}

#[test]
fn an_accepted_answer_adds_no_note_and_a_refused_one_says_why() {
    use crate::tui::not_done::tests::done_ask;
    let mut app = App::default();
    let command = crate::tui::keys::asks::tests::ask(7, "all", "ls", &["ls"]);
    app.update(Msg::Asks(vec![command, done_ask(8)]));
    app.asks.answer(7);
    app.update(Msg::Answered {
        id: 7,
        reply: Ok(()),
    });
    assert!(app.entries().is_empty(), "forged posts what you answered");
    app.update(Msg::Answered {
        id: 7,
        reply: Err("it was answered already".into()),
    });
    assert_eq!(
        app.entries()[0].text,
        "ask 7 is still open: it was answered already"
    );
    assert!(!app.asks.answering(7), "its card comes back");
    // One that's gone isn't open, nor is one that's asked anew.
    for id in [6, 8] {
        app.update(Msg::Answered {
            id,
            reply: Err("#80 has changed".into()),
        });
        let said = &app.entries().last().expect("a note").text;
        assert_eq!(said, "forge: #80 has changed");
    }
}

#[test]
fn channels_say_which_bot_gets_messages_without_a_mention() {
    let mut app = App::default();
    let channel = |name: &str, default_bot: Option<&str>| ChannelInfo {
        name: name.into(),
        members: Vec::new(),
        default_bot: default_bot.map(String::from),
        instructions: None,
    };
    app.update(Msg::Channels(vec![
        channel("all", Some("lead")),
        channel("@developer", None),
    ]));
    assert_eq!(app.channels, ["all"], "bot chats are listed with the bots");
    assert_eq!(app.running(), 0);
}

#[test]
fn opening_a_channel_loads_its_history_once() {
    let mut app = App::default();
    assert_eq!(
        app.open("@developer"),
        [Effect::Request(Request::LoadHistory("@developer".into()))]
    );
    app.update(Msg::History {
        channel: "@developer".into(),
        page: Page::new(Vec::new()),
    });
    app.open("all");
    assert!(app.open("@developer").is_empty());
}

#[test]
fn frames_pass_only_while_something_moves() {
    let mut app = App::default();
    assert!(!app.animating(), "a still screen isn't drawn again");
    let bot = |status| forge_proto::BotInfo {
        id: "developer".into(),
        name: "developer".into(),
        description: String::new(),
        status,
        run: None,
        notes: 0,
    };
    for (status, moves) in [
        (forge_proto::BotStatus::Idle, false),
        (forge_proto::BotStatus::Waiting, false),
        (forge_proto::BotStatus::Interrupted, false),
        (forge_proto::BotStatus::Queued, false),
        (forge_proto::BotStatus::Running, true),
    ] {
        app.update(Msg::Bots(vec![bot(status)]));
        assert_eq!(app.animating(), moves, "{status:?}");
    }
    assert!(app.update(Msg::Tick).is_empty());
    assert_eq!(app.frame, 1);
    app.update(Msg::Bots(Vec::new()));
    app.update(delta("On it"));
    assert!(app.animating(), "a reply being written moves too");
}

/// What the app does for an event of `kind` that says nothing more.
fn heard(app: &mut App, kind: &str) -> Vec<Effect> {
    app.update(Msg::Event(EventRecord {
        seq: 1,
        factory: "acme".into(),
        ts_ms: 1,
        kind: kind.into(),
        subject: String::new(),
        data: json!({}),
    }))
}

/// A bot's request for work says where it would work, and what keeps it
/// from starting: linking the folder makes that warning go.
#[test]
fn an_open_ask_is_read_again_when_a_project_or_a_folder_changes() {
    for screen in [
        Screen::Chat,
        Screen::Board,
        Screen::Factory,
        Screen::Waiting,
        Screen::Files,
        Screen::Memory,
        Screen::Settings,
    ] {
        let mut app = App::default();
        app.show(screen, Focus::Navigating);
        for kind in ["folder.linked", "folder.unlinked", "project.changed"] {
            let effects = heard(&mut app, kind);
            assert!(
                effects.contains(&Effect::Request(Request::LoadAsks)),
                "{kind} on {screen:?}: {effects:?}"
            );
        }
    }
}

#[test]
fn the_screen_on_show_loads_again_what_an_event_changes() {
    let files = App::load_files();
    let listed = [
        Effect::Request(Request::LoadChannels),
        Effect::Request(Request::LoadBots),
    ];
    let mut app = App::default();
    assert_eq!(heard(&mut app, "artifact.pinned"), []);
    assert_eq!(heard(&mut app, "factory.loaded"), listed);
    assert_eq!(heard(&mut app, "memory.saved"), []);

    app.show(Screen::Files, Focus::Within);
    assert_eq!(
        heard(&mut app, "artifact.pinned"),
        std::slice::from_ref(&files)
    );
    let mut loaded = vec![files];
    loaded.extend(listed.clone());
    assert_eq!(heard(&mut app, "factory.loaded"), loaded);
    assert_eq!(heard(&mut app, "channel.created"), loaded);
    // One a load made: its factory.loaded brings all of that.
    let made = app.update(Msg::Event(EventRecord {
        seq: 2,
        factory: "acme".into(),
        ts_ms: 1,
        kind: "channel.created".into(),
        subject: "channel:ops".into(),
        data: json!({ "name": "ops", "snapshot": "ab12" }),
    }));
    assert_eq!(made, []);

    app.screen = Screen::Memory;
    app.memory.bot = "qa".into();
    assert_eq!(heard(&mut app, "memory.saved"), [app.memory.load()]);
    assert_eq!(heard(&mut app, "artifact.pinned"), []);
}

/// Until you go to the runs, the newest is selected, wherever else you are
/// in a list as they start.
#[test]
fn runs_that_start_while_you_are_elsewhere_leave_the_newest_selected() {
    use crate::tui::keys::tests::run;
    let mut app = App::default();
    app.update(Msg::Runs(vec![run(7, "all", RunStatus::Completed)]));
    app.show(Screen::Board, Focus::Within);
    app.update(Msg::Runs(vec![
        run(8, "all", RunStatus::Running),
        run(7, "all", RunStatus::Completed),
    ]));
    app.open_part(Part::Runs);
    assert_eq!(app.selected_run().map(|r| r.number), Some(8));
}

/// `d` and `r` act on the run you chose, also once a newer one comes above.
#[test]
fn the_selected_run_stays_selected_when_another_starts() {
    use crate::tui::keys::tests::run;
    let list = |numbers: &[u64]| {
        let runs = numbers
            .iter()
            .map(|n| run(*n, "all", RunStatus::Interrupted));
        Msg::Runs(runs.collect())
    };
    let mut app = App::default();
    app.open_part(Part::Runs);
    app.focus = Focus::Navigating;
    app.update(list(&[2, 1]));
    app.update(list(&[3, 2, 1]));
    assert_eq!(app.run_cursor, 0, "the newest, until you go to the list");
    app.focus = Focus::Within;
    app.update(list(&[4, 3, 2, 1]));
    assert_eq!(app.runs[app.run_cursor].number, 3);
    app.update(list(&[4]));
    assert_eq!(app.run_cursor, 0, "it's gone");
}

/// The chat shows a message itself, so all it says is what went wrong.
#[test]
fn what_came_of_a_post_is_said_in_the_chat_only_when_something_is_wrong() {
    let mut app = App::default();
    let notes = |app: &App| -> Vec<String> {
        let entries = app.entries().iter();
        entries.map(|e| e.text.clone()).collect()
    };
    let mut came = |answer| {
        let message = Outgoing::in_chat("all", "@lead hi");
        app.update(Msg::Posted { message, answer });
        notes(&app)
    };
    let started = Posted {
        bots: vec!["lead".into()],
        ..Posted::default()
    };
    assert!(came(Ok(started)).is_empty());
    came(Ok(Posted {
        unknown: vec!["ghost".into(), "qa2".into()],
        ..Posted::default()
    }));
    assert_eq!(
        came(Err("the message is too long".into())),
        [
            "no bot called @ghost, @qa2",
            "forge: the message is too long"
        ]
    );
}
