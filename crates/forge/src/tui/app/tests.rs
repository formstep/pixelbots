//! The app's tests: what each message and event does to its state.

use super::*;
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

pub fn delta(text: &str) -> Msg {
    Msg::Delta(RunDelta {
        factory: "acme".into(),
        run: 1,
        run_id: "run-1".into(),
        reply: 0,
        bot: "developer".into(),
        channel: "all".into(),
        text: text.into(),
    })
}

#[test]
fn connecting_loads_everything_and_drops_stale_streams() {
    let mut app = App::default();
    app.update(delta("half a"));
    let effects = app.update(Msg::Connected {
        daemon: "0.1.0".into(),
        factory: "acme".into(),
    });
    assert!(app.streams.is_empty());
    assert_eq!(
        effects,
        [
            Effect::Request(Request::LoadChannels),
            Effect::Request(Request::LoadBots),
            Effect::Request(Request::LoadRuns),
            Effect::Request(Request::LoadAsks),
            Effect::Request(Request::LoadHistory("all".into())),
            Effect::Request(Request::LoadProject),
            Effect::Request(Request::LoadActivity)
        ]
    );
}

#[test]
fn a_streamed_reply_becomes_its_message() {
    let mut app = App::default();
    app.update(delta("Hel"));
    app.update(delta("lo\u{1b}[2J"));
    assert_eq!(app.streams[0].text, "Hello", "escape sequences are removed");

    let reply = message(2, "all", "developer", "bot", "Hello");
    app.update(posted(5, &reply));
    assert!(app.streams.is_empty());
    assert_eq!(app.entries()[0].text, "Hello");
    assert_eq!(app.last_seq, 5);
}

/// The stored reply can come before its last pieces, and a run posts
/// reply after reply: the late pieces open no second "writing" reply, and
/// the next reply's pieces stream.
#[test]
fn late_pieces_of_a_stored_reply_dont_stream_again() {
    let mut app = App::default();
    app.update(delta("Hel"));
    let reply = message(2, "all", "developer", "bot", "Hello");
    app.update(posted(5, &reply));
    app.update(delta("lo"));
    assert!(app.streams.is_empty(), "{:?}", app.streams);
    app.update(delta("Next"));
    assert_eq!(app.streams[0].text, "Next");
}

#[test]
fn history_and_events_never_show_a_message_twice() {
    let mut app = App::default();
    let m = message(1, "all", "you", "you", "hi");
    app.update(posted(1, &m));
    app.update(Msg::History {
        channel: "all".into(),
        messages: vec![m],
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
    assert_eq!(app.streams.len(), 1, "still being written");
    assert_eq!(app.update(run_changed(10, RunStatus::Interrupted)), reload);
    assert!(app.streams.is_empty());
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
        }))
    };
    let (first, second) = (
        run(2, "all", RunStatus::Running),
        run(1, "all", RunStatus::Completed),
    );
    let mut app = App::default();
    let listed = Msg::Runs(vec![first.clone(), second.clone()]);
    assert!(app.update(listed.clone()).is_empty(), "not while in chat");
    app.screen = Screen::Runs;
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
    let mut app = App::default();
    app.answering.insert(7);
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
    assert!(!app.answering.contains(&7), "its card comes back");
}

#[test]
fn channels_say_which_bot_gets_messages_without_a_mention() {
    let mut app = App::default();
    let channel = |name: &str, default_bot: Option<&str>| ChannelInfo {
        name: name.into(),
        members: Vec::new(),
        default_bot: default_bot.map(String::from),
    };
    app.update(Msg::Channels(vec![
        channel("all", Some("product-owner")),
        channel("@developer", None),
    ]));
    assert_eq!(app.channels, ["all"], "bot chats are listed with the bots");
    assert_eq!(
        app.routes.get("all").map(String::as_str),
        Some("product-owner")
    );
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
        messages: Vec::new(),
    });
    app.open("all");
    assert!(app.open("@developer").is_empty());
}
