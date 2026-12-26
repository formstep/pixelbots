//! What a call leaves behind once its run has ended.

use super::*;
use crate::daemon::DaemonConfig;
use crate::runs::slots::{self, Line};
use crate::testing::{FACTORY, config, new_run};
use crate::tools::FileChange;
use forge_core::run::{FileOp, RunStatus};
use forge_store::{channels, events, setups, snapshots};
use serde_json::{Value, json};

/// A run of the developer in its own chat, being driven, with its setup open.
async fn driven() -> (tempfile::TempDir, Agent) {
    let (home, agent) = without_a_setup().await;
    let open = |tx: &mut forge_store::Tx<'_>| setups::started(tx, "developer", "r");
    agent.host.write(1, open).await.expect("its setup is open");
    (home, agent)
}

/// [`driven`], with no setup.
pub(in crate::runs) async fn without_a_setup() -> (tempfile::TempDir, Agent) {
    let home = tempfile::tempdir().expect("a home");
    let cfg = DaemonConfig {
        // Never started: the tests make the calls.
        claude: Some("/usr/bin/true".into()),
        ..config(home.path())
    };
    let daemon = Daemon::start(cfg).await.expect("forged starts");
    let factory = home.path().join(FACTORY);
    forge_testkit::write_factory(&factory);
    let toml = "[bot]\nid = \"developer\"\nname = \"Developer\"\n[permissions.board]\n\
                create_card = \"always\"\npropose_brief = \"always\"\n";
    forge_testkit::write(&factory, "bots/developer/bot.toml", toml);
    let host = daemon.register(FACTORY, &factory).await.expect("a factory");
    let made = host.write(1, |tx| {
        snapshots::put(tx, "snap", "{}")?;
        channels::ensure(tx, "@developer", "bot")?;
        runs::insert(tx, new_run("r", "developer", "@developer"))
    });
    let run = made.await.expect("a run");
    let control = Arc::new(RunControl::default());
    let slots = slots::acquire(&daemon, &host, Line::Ordinary, &control).await;
    let place = (Line::Ordinary, slots.expect("a place"));
    let prepared = crate::runs::prepare(&daemon, &host, &run, &control, place).await;
    let crate::runs::Prepared::Ready(agent) = prepared.expect("read") else {
        panic!("it can't run");
    };
    (home, *agent)
}

/// End `agent`'s run in the store alone, as a cancel does that comes just as
/// your yes takes the run on: its task isn't told yet.
async fn cancelled(agent: &Agent) {
    let ends = |tx: &mut forge_store::Tx<'_>| {
        runs::set_status(tx, "r", RunStatus::Cancelled, None, None).map(drop)
    };
    agent.host.write(2, ends).await.expect("cancelled");
}

/// The kinds of the events after `seq`, but for the log's of the call itself.
async fn told_since(agent: &Agent, seq: i64) -> Vec<String> {
    let read = move |c: &forge_store::Connection| events::after(c, seq, 100);
    let events = agent.host.store.read(read).await.expect("read");
    let of_the_call = [ToolCalled::KIND, "permission.decided"];
    let kinds = events.into_iter().map(|e| e.kind);
    kinds
        .filter(|k| !of_the_call.contains(&k.as_str()))
        .collect()
}

async fn last_seq(agent: &Agent) -> i64 {
    agent.host.store.read(events::last_seq).await.expect("read")
}

fn call(tool: &str, args: &Value) -> ToolCall {
    ToolCall {
        id: "call_1".into(),
        name: tool.into(),
        arguments: args.to_string(),
        message: None,
    }
}

/// A yes and a cancel at the same moment: the run goes on for the yes while
/// the cancel ends it, and the call that waited still runs. It changes
/// nothing on the board, in memories, in notes, in what waits for you or in a
/// setup. While its run goes on, the same call does.
#[tokio::test]
async fn a_run_that_has_ended_writes_nothing_more() {
    for (tool, args) in [
        ("create_card", json!({ "title": "Flaky test" })),
        ("save_memory", json!({ "text": "Seed the db first." })),
        (
            "leave_note",
            json!({ "bot": "lead", "text": "The db is seeded." }),
        ),
        (
            "propose_brief",
            json!({ "name": "csv", "content": "# CSV\n\nExport.\n", "reason": "Asked." }),
        ),
        ("finish_setup", json!({})),
    ] {
        for ends in [false, true] {
            let (_home, mut agent) = driven().await;
            if ends {
                cancelled(&agent).await;
            }
            let before = last_seq(&agent).await;
            let settled = agent.settle("r/1/0".into(), call(tool, &args)).await;
            let Settled::Answered { text, ok, .. } = settled.expect("settled") else {
                panic!("{tool} waits");
            };
            let told = told_since(&agent, before).await;
            if ends {
                assert_eq!((text.as_str(), ok), (RUN_ENDED, false), "{tool}");
                assert_eq!(told, Vec::<String>::new(), "{tool}");
            } else {
                assert!(ok && !told.is_empty(), "{tool}: {text}");
            }
        }
    }
}

/// Nor does it write or remove one of its project's files (ADR 55), which a
/// setup may not either way.
#[tokio::test]
async fn a_run_that_has_ended_writes_no_project_file() {
    let written = json!({ "file": "plan.md", "text": "Seed the db first." });
    let file = json!({ "file": "plan.md" });
    for ends in [false, true] {
        let (_home, mut agent) = without_a_setup().await;
        let mut said = Vec::new();
        for (key, tool, args) in [
            ("r/1/0", "write_kept_file", &written),
            ("r/2/0", "remove_kept_file", &file),
        ] {
            // The file it would remove was written while the run went on.
            if ends && tool == "remove_kept_file" {
                cancelled(&agent).await;
            }
            let before = last_seq(&agent).await;
            let settled = agent.settle(key.into(), call(tool, args)).await;
            let Settled::Answered { text, ok, .. } = settled.expect("settled") else {
                panic!("{tool} waits");
            };
            said.push((ok, text, told_since(&agent, before).await));
        }
        let removed = &said[1];
        assert!(said[0].0, "{said:?}");
        assert_eq!(removed.0, !ends, "{said:?}");
        if ends {
            assert_eq!((removed.1.as_str(), &removed.2), (RUN_ENDED, &Vec::new()));
            let before = last_seq(&agent).await;
            let anew = json!({ "file": "other.md", "text": "x" });
            let settled = agent.settle("r/3/0".into(), call("write_kept_file", &anew));
            let Settled::Answered { text, ok, .. } = settled.await.expect("settled") else {
                panic!("it waits");
            };
            assert_eq!((text.as_str(), ok), (RUN_ENDED, false));
            assert_eq!(told_since(&agent, before).await, Vec::<String>::new());
        } else {
            assert_eq!(removed.2, ["file.changed"]);
        }
    }
}

/// What a call did before its run ended is done: the file it wrote is
/// recorded all the same, and its step is closed.
#[tokio::test]
async fn what_a_call_did_before_its_run_ended_stays_on_record() {
    let (_home, mut agent) = driven().await;
    let start = |tx: &mut forge_store::Tx<'_>| {
        let step = NewStep {
            run_id: "r",
            kind: StepKind::ToolCall,
            tool: Some("write_file"),
            args: Some("{}"),
            side_effect: true,
            idempotency_key: Some("r/1/0"),
            summary: Some("write_file a"),
        };
        steps::start(tx, step)
    };
    let n = agent.host.write(1, start).await.expect("started");
    cancelled(&agent).await;
    let before = last_seq(&agent).await;
    let change = FileChange {
        path: "/p/a".into(),
        op: FileOp::Write,
        before: None,
        after: Some("h".into()),
        shown: "a".into(),
        lines: None,
    };
    let step = Started {
        n,
        tool: "write_file".into(),
        summary: "write_file a".into(),
    };
    let outcome = Outcome::done("Wrote a.", Some(change));
    let made = call("write_file", &json!({}));
    let answered = agent.answer(Some(step), &made, outcome).await;
    assert_eq!(answered.expect("answered"), ("Wrote a.".to_string(), true));
    assert_eq!(told_since(&agent, before).await, ["file.written"]);
    let step = agent.host.store.read(|c| steps::by_key(c, "r", "r/1/0"));
    let step = step.await.expect("read").expect("a step");
    assert_eq!(step.status, StepStatus::Finished);
    assert_eq!(step.output.as_deref(), Some("Wrote a."));
}
