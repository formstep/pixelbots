//! M0's "usable when" (spec §19), with the real binary and the real client:
//! two clients stream the same reply; `kill -9` mid-reply leaves the run
//! interrupted with its step unknown; resuming completes it. And a bot's
//! session never outlives a killed daemon.

#[path = "survives_kill/arriving.rs"]
mod arriving;
#[path = "survives_kill/chaos.rs"]
mod chaos;
#[path = "survives_kill/copies.rs"]
mod copies;
#[path = "survives_kill/deleting.rs"]
mod deleting;
#[path = "survives_kill/deleting_bots.rs"]
mod deleting_bots;
#[path = "survives_kill/done.rs"]
mod done;
#[path = "survives_kill/findings.rs"]
mod findings;
#[path = "survives_kill/first_run.rs"]
mod first_run;
#[path = "survives_kill/folder.rs"]
mod folder;
#[path = "survives_kill/plans.rs"]
mod plans;
#[path = "survives_kill/reports.rs"]
mod reports;
#[path = "survives_kill/workflow_chaos.rs"]
mod workflow_chaos;

use forge::Client;
use forge_proto::{
    EventRecord, MessageInfo, Notification, PathParams, PostParams, PostResult, RunDelta,
    RunDetail, RunParams, RunStatus, RunSummary, StepStatus, SubscribeParams, SubscribeResult,
    method, notify,
};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::timeout;

const WAIT: Duration = Duration::from_secs(20);

struct Forged {
    child: Child,
    socket: PathBuf,
}

impl Forged {
    async fn start(home: &Path) -> Self {
        Self::start_with(home, &[]).await
    }

    /// Start forged with these variables set too.
    async fn start_with(home: &Path, vars: &[(&str, &str)]) -> Self {
        let child = Command::new(env!("CARGO_BIN_EXE_forged"))
            .envs(vars.iter().copied())
            .env("FORGE_HOME", home)
            .env("FORGE_CLAUDE", env!("CARGO_BIN_EXE_forge-fake-claude"))
            .env("FORGE_FAKE_DELAY_MS", "60")
            .env("FORGE_LOG", "warn")
            .stdout(Stdio::null())
            .spawn()
            .expect("start forged");
        Self::up(child, home).await
    }

    /// `child`, a forged that was started for `home`, once it answers.
    async fn up(child: Child, home: &Path) -> Self {
        let socket = home.join("forged.sock");
        timeout(WAIT, async {
            while Client::connect(&socket).await.is_err() {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        })
        .await
        .expect("forged comes up");
        Self { child, socket }
    }

    async fn client(&self) -> Client {
        Client::connect(&self.socket).await.expect("connect")
    }

    /// SIGKILL: no chance to clean up, like a crash or `kill -9`.
    fn kill(mut self) {
        self.child.kill().expect("kill forged");
        self.child.wait().expect("reap forged");
    }
}

impl Drop for Forged {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// forged started with a pipe beside its stdin, stdout and stderr, as a
/// terminal's shell may leave one open for what it starts. It ends for its
/// reader once nobody holds it: neither forged nor a program it started.
#[tokio::test(flavor = "multi_thread")]
async fn a_descriptor_forged_is_given_is_closed_as_it_starts() {
    let home = tempfile::tempdir().expect("a folder");
    let (mut given, end) = std::io::pipe().expect("a pipe");
    let child = Command::new("/bin/sh")
        .args(["-c", r#"exec 9>&1 17>&1 >/dev/null; exec "$0""#])
        .arg(env!("CARGO_BIN_EXE_forged"))
        .env("FORGE_HOME", home.path())
        .env("FORGE_LOG", "warn")
        .stdout(end)
        .spawn()
        .expect("start forged");
    let forged = Forged::up(child, home.path()).await;

    let read = tokio::task::spawn_blocking(move || {
        std::io::Read::read_to_end(&mut given, &mut Vec::new())
    });
    let ended = timeout(WAIT, read).await.expect("forged closed it");
    assert_eq!(ended.expect("read").expect("a pipe's end"), 0);
    forged.client().await;
}

async fn subscribe(client: &mut Client) -> UnboundedReceiver<Notification> {
    let notes = client.notifications();
    let _: SubscribeResult = client
        .call(
            method::SUBSCRIBE,
            SubscribeParams {
                factory: None,
                since_seq: None,
                deltas: true,
            },
        )
        .await
        .expect("subscribe");
    notes
}

/// Collect streamed text for `run` until at least `words` deltas arrived.
async fn deltas(notes: &mut UnboundedReceiver<Notification>, run: u64, words: usize) -> String {
    let mut text = String::new();
    let mut count = 0;
    timeout(WAIT, async {
        while count < words {
            let n = notes.recv().await.expect("notification");
            if n.method == notify::RUN_DELTA {
                let d: RunDelta = serde_json::from_value(n.params).expect("a run.delta");
                if d.run == run {
                    text.push_str(&d.text);
                    count += 1;
                }
            }
        }
    })
    .await
    .expect("deltas arrive");
    text
}

async fn event(notes: &mut UnboundedReceiver<Notification>, kind: &str) -> EventRecord {
    timeout(WAIT, async {
        loop {
            let n = notes.recv().await.expect("notification");
            if n.method == notify::EVENT {
                let e: EventRecord = serde_json::from_value(n.params).expect("an event");
                if e.kind == kind {
                    return e;
                }
            }
        }
    })
    .await
    .unwrap_or_else(|_| panic!("no {kind} event"))
}

async fn run_detail(client: &Client, run: u64) -> RunDetail {
    client
        .call(method::RUN_GET, RunParams { factory: None, run })
        .await
        .expect("run.get")
}

#[tokio::test(flavor = "multi_thread")]
async fn a_killed_daemon_leaves_an_interrupted_run_that_resumes() {
    let home = tempfile::tempdir().unwrap();
    let factory = forge_testkit::temp_factory();

    // Two clients watch one reply stream.
    let forged = Forged::start(home.path()).await;
    let mut alice = forged.client().await;
    let mut bob = forged.client().await;
    let _: serde_json::Value = alice
        .call(
            method::FACTORY_REGISTER,
            PathParams {
                path: factory.path().display().to_string(),
            },
        )
        .await
        .expect("register");
    let mut alice_notes = subscribe(&mut alice).await;
    let mut bob_notes = subscribe(&mut bob).await;

    let posted: PostResult = alice
        .call(
            method::CHANNEL_POST,
            PostParams {
                factory: None,
                channel: "all".into(),
                text: "@developer please explain the build".into(),
            },
        )
        .await
        .expect("post");
    assert_eq!(posted.runs.len(), 1);
    let run = posted.runs[0].number;

    let seen_by_alice = deltas(&mut alice_notes, run, 4).await;
    let seen_by_bob = deltas(&mut bob_notes, run, 4).await;
    assert_eq!(
        seen_by_alice, seen_by_bob,
        "both clients see the same reply"
    );
    assert!(
        seen_by_alice.starts_with("Hi, I'm Developer"),
        "{seen_by_alice}"
    );

    // Kill it mid-reply.
    forged.kill();

    // It comes back with the run interrupted and its step unknown.
    let forged = Forged::start(home.path()).await;
    let mut carol = forged.client().await;
    let detail = run_detail(&carol, run).await;
    assert_eq!(detail.run.status, RunStatus::Interrupted);
    assert_eq!(detail.steps.len(), 1);
    assert_eq!(detail.steps[0].status, StepStatus::Unknown);

    // Resuming finishes the reply.
    let mut carol_notes = subscribe(&mut carol).await;
    let resumed: RunSummary = carol
        .call(method::RUN_RESUME, RunParams { factory: None, run })
        .await
        .expect("resume");
    assert_eq!(resumed.status, RunStatus::Queued);
    event(&mut carol_notes, "run.completed").await;

    let detail = run_detail(&carol, run).await;
    assert_eq!(detail.run.status, RunStatus::Completed);
    let statuses: Vec<_> = detail.steps.iter().map(|s| s.status).collect();
    assert_eq!(statuses, [StepStatus::Unknown, StepStatus::Finished]);

    let history: Vec<MessageInfo> = carol
        .call(
            method::CHANNEL_HISTORY,
            serde_json::json!({ "channel": "all", "limit": 10 }),
        )
        .await
        .unwrap();
    let authors: Vec<_> = history.iter().map(|m| m.author.as_str()).collect();
    assert_eq!(authors, ["you", "forge", "developer"]);
    assert!(history[1].text.contains("was interrupted"));
}

#[tokio::test(flavor = "multi_thread")]
async fn clients_must_say_hello_and_speak_a_known_protocol() {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    let home = tempfile::tempdir().unwrap();
    let forged = Forged::start(home.path()).await;

    let stream = tokio::net::UnixStream::connect(&forged.socket)
        .await
        .unwrap();
    let (read, mut write) = stream.into_split();
    let mut lines = BufReader::new(read).lines();
    let mut ask = async |line: &str| {
        write.write_all(line.as_bytes()).await.unwrap();
        let reply = lines.next_line().await.unwrap().unwrap();
        serde_json::from_str::<serde_json::Value>(&reply).unwrap()
    };

    let early = ask("{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"daemon.status\"}\n").await;
    assert_eq!(early["error"]["code"], forge_proto::code::HELLO_REQUIRED);

    let future = ask(
        "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"session.hello\",\"params\":{\"client\":\"t\",\"protocol\":99}}\n",
    )
    .await;
    assert_eq!(future["error"]["code"], forge_proto::code::VERSION_MISMATCH);

    for (id, protocol) in [
        (3, forge_proto::MIN_PROTOCOL_VERSION - 1),
        (4, forge_proto::PROTOCOL_VERSION + 1),
    ] {
        let hello = serde_json::json!({ "jsonrpc": "2.0", "id": id, "method": "session.hello",
            "params": { "client": "t", "protocol": protocol } });
        let refused = ask(&format!("{hello}\n")).await;
        assert_eq!(
            refused["error"]["code"],
            forge_proto::code::VERSION_MISMATCH,
            "{protocol}"
        );
    }
    // A client one version back is still served.
    let hello = serde_json::json!({ "jsonrpc": "2.0", "id": 5, "method": "session.hello",
        "params": { "client": "t", "protocol": forge_proto::MIN_PROTOCOL_VERSION } });
    let back = ask(&format!("{hello}\n")).await;
    assert_eq!(back["result"]["protocol"], forge_proto::PROTOCOL_VERSION);

    let garbage = ask("not json\n").await;
    assert_eq!(garbage["error"]["code"], forge_proto::code::PARSE_ERROR);
}

/// A model the test scripts, on a socket in `home`, for the fake `claude`
/// that `forged` starts: `FORGE_FAKE_MODEL` names it.
fn scripted_model(
    home: &Path,
    turns: Vec<forge_llm::FakeTurn>,
) -> (std::sync::Arc<forge_llm::FakeModel>, String) {
    let model = home.join("model.sock");
    let fake = std::sync::Arc::new(forge_llm::FakeModel::scripted(turns, Duration::ZERO));
    let listener = tokio::net::UnixListener::bind(&model).expect("the model's socket");
    tokio::spawn(forge_llm::serve(std::sync::Arc::clone(&fake), listener));
    (fake, model.display().to_string())
}

/// Register the factory and give its main project a folder, which a bot's
/// commands run in.
async fn register_and_link(you: &Client, factory: &Path) -> tempfile::TempDir {
    let _: serde_json::Value = you
        .call(
            method::FACTORY_REGISTER,
            PathParams {
                path: factory.display().to_string(),
            },
        )
        .await
        .expect("register");
    let project = tempfile::tempdir().expect("a project folder");
    let folder = serde_json::json!({ "name": "app", "path": project.path() });
    let there = serde_json::json!({ "name": "test-factory", "folder": { "to": "app" } });
    for (method, params) in [
        (method::FOLDER_LINK, serde_json::json!({ "folder": folder })),
        (method::PROJECT_CHANGE, there),
    ] {
        let _: serde_json::Value = you.call(method, params).await.expect(method);
    }
    project
}

/// Post in the lead's chat; the number of the run it starts.
async fn post(you: &Client, text: &str) -> u64 {
    let posted: PostResult = you
        .call(
            method::CHANNEL_POST,
            PostParams {
                factory: None,
                channel: "all".into(),
                text: text.into(),
            },
        )
        .await
        .expect("post");
    posted.runs[0].number
}

/// While a bot's session waits on a call you're asked about, `kill -9`
/// forged: the session's bridge sees forged gone and takes the session down
/// with it, so no `claude` is left waiting on a call nobody will answer.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_dies_with_a_killed_daemon() {
    use forge_llm::FakeTurn;
    let home = tempfile::tempdir().expect("a home");
    let factory = forge_testkit::temp_factory();
    let (_model, socket) = scripted_model(
        home.path(),
        vec![FakeTurn::call(
            "",
            "run_command",
            &serde_json::json!({ "command": "echo hi" }),
        )],
    );
    let forged = Forged::start_with(home.path(), &[("FORGE_FAKE_MODEL", &socket)]).await;
    let mut you = forged.client().await;
    let _project = register_and_link(&you, factory.path()).await;
    let mut notes = subscribe(&mut you).await;
    let number = post(&you, "@developer say hi").await;
    event(&mut notes, "approval.requested").await;
    let run = run_detail(&you, number).await.run.id;
    let pid = std::fs::read_to_string(
        home.path()
            .join("sessions")
            .join(run)
            .join("fake-claude.pid"),
    )
    .expect("the session's pid");
    let alive = || {
        Command::new("kill")
            .args(["-0", pid.trim()])
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    };
    assert!(alive(), "the session waits on its call");

    forged.kill();
    timeout(WAIT, async {
        while alive() {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("the session ends with forged");
}

/// Say yes to an ask, and to each budget ask after it, until the run ends.
async fn go_on_until_done(you: &Client, notes: &mut UnboundedReceiver<Notification>, ask: u64) {
    let mut id = ask;
    loop {
        let _: serde_json::Value = you
            .call(
                method::APPROVAL_RESOLVE,
                forge_proto::ApprovalResolveParams {
                    factory: None,
                    id,
                    answer: forge_proto::GrantScope::Once,
                    command: None,
                    words: None,
                },
            )
            .await
            .expect("go on");
        let next = timeout(WAIT, async {
            loop {
                let n = notes.recv().await.expect("notification");
                if n.method == notify::EVENT {
                    let e: EventRecord = serde_json::from_value(n.params).expect("an event");
                    if (e.kind == "approval.requested" && e.data["id"].as_u64() != Some(id))
                        || e.kind == "run.completed"
                        || e.kind == "run.failed"
                    {
                        return e;
                    }
                }
            }
        })
        .await
        .expect("an ask or the end");
        if next.kind != "approval.requested" {
            assert_eq!(next.kind, "run.completed");
            return;
        }
        id = next.data["id"].as_u64().expect("an ask's id");
    }
}

/// forged is killed while a call that ran is held at the token budget,
/// before its result went back: after a restart you go on, and the resumed
/// session hears the result, not only Claude Code's "cut off".
#[tokio::test(flavor = "multi_thread")]
async fn a_result_held_at_the_budget_survives_a_killed_daemon() {
    use forge_core::conversation::Role;
    use forge_llm::FakeTurn;
    let home = tempfile::tempdir().expect("a home");
    let factory = forge_testkit::temp_factory();
    let bot = factory.path().join("bots/developer/bot.toml");
    let mut toml = std::fs::read_to_string(&bot).expect("bot.toml");
    toml.push_str(
        "\n[permissions]\ncommands = [{ rule = \"echo …\", mode = \"always\" }]\n\
         [budgets]\ntokens = 10\n",
    );
    std::fs::write(&bot, toml).expect("bot.toml written");
    let (fake, socket) = scripted_model(
        home.path(),
        vec![
            FakeTurn::call(
                "",
                "run_command",
                &serde_json::json!({ "command": "echo held-result" }),
            ),
            FakeTurn::text("Done."),
        ],
    );
    let forged = Forged::start_with(home.path(), &[("FORGE_FAKE_MODEL", &socket)]).await;
    let mut you = forged.client().await;
    let _project = register_and_link(&you, factory.path()).await;
    let mut notes = subscribe(&mut you).await;
    let number = post(&you, "@developer echo").await;
    let asked = event(&mut notes, "approval.requested").await;
    assert_eq!(asked.data["kind"], "budget");
    let detail = run_detail(&you, number).await;
    assert_eq!(
        detail.steps.iter().filter(|s| s.tool.is_some()).count(),
        1,
        "the call ran"
    );
    drop((you, notes));
    forged.kill();

    let forged = Forged::start_with(home.path(), &[("FORGE_FAKE_MODEL", &socket)]).await;
    let mut you = forged.client().await;
    let mut notes = subscribe(&mut you).await;
    assert_eq!(
        run_detail(&you, number).await.run.status,
        RunStatus::Waiting
    );
    let ask = asked.data["id"].as_u64().expect("an ask's id");
    go_on_until_done(&you, &mut notes, ask).await;
    let last = fake.requests().pop().expect("a request");
    let told = last
        .messages
        .iter()
        .any(|m| m.role == Role::User && m.content.contains("held-result\n[exit code 0]"));
    assert!(told, "the call's result reached the resumed session");
}

/// M5's "usable when" (spec §19): a workflow run on its own branch whose
/// forged is killed in its third step goes on at its third step: that
/// step's run, cut off as it only spoke, goes on by itself (spec §7.4), and
/// no step starts again.
#[tokio::test(flavor = "multi_thread")]
async fn a_workflow_killed_in_step_3_resumes_at_step_3() {
    use forge_proto::WorkflowStatus;
    use forge_proto::{AttemptStatus, WorkflowRunInfo, WorkflowRunParams, WorkflowStartParams};
    let home = tempfile::tempdir().unwrap();
    let factory = forge_testkit::temp_factory();
    let step = |key| format!("\n[[step]]\nkey = \"{key}\"\nkind = \"bot\"\nbot = \"developer\"\n");
    let steps = ["one", "two", "three", "four"].map(step).concat();
    let steps = format!("[workflow]\nid = \"four\"\nversion = 1\nworkspace = \"branch\"\n{steps}");
    forge_testkit::write(factory.path(), "workflows/four.toml", &steps);
    let forged = Forged::start(home.path()).await;
    let mut you = forged.client().await;
    let project = register_and_link(&you, factory.path()).await;
    let git = |args: &[&str]| {
        let done = std::process::Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args(args)
            .current_dir(project.path())
            .status()
            .expect("git");
        assert!(done.success(), "git {args:?}");
    };
    git(&["init", "-q"]);
    git(&["commit", "-q", "--allow-empty", "-m", "first"]);
    let mut notes = subscribe(&mut you).await;
    let start = WorkflowStartParams {
        factory: None,
        workflow: "four".into(),
        project: None,
        commit: None,
        card: None,
    };
    let started: WorkflowRunInfo = you
        .call(method::WORKFLOW_START, start)
        .await
        .expect("it starts");
    assert_eq!(started.branch.as_deref(), Some("forge/four-1"));

    // Kill it as step three's run speaks.
    deltas(&mut notes, 3, 2).await;
    forged.kill();

    let forged = Forged::start(home.path()).await;
    let you = forged.client().await;
    let get = WorkflowRunParams {
        factory: None,
        number: started.number,
    };
    let done = timeout(WAIT, async {
        loop {
            let run: WorkflowRunInfo = you
                .call(method::WORKFLOW_GET_RUN, get.clone())
                .await
                .expect("workflow.get_run");
            if run.status != WorkflowStatus::Running {
                return run;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .expect("it ends");
    assert_eq!(done.status, WorkflowStatus::Completed, "{done:#?}");
    let tried: Vec<_> = done
        .attempts
        .iter()
        .map(|a| (a.step.as_str(), a.attempt, a.status, a.run))
        .collect();
    let passed = AttemptStatus::Passed;
    assert_eq!(
        tried,
        [
            ("one", 1, passed, Some(1)),
            ("two", 1, passed, Some(2)),
            ("three", 1, passed, Some(3)),
            ("four", 1, passed, Some(4)),
        ]
    );
    let three = run_detail(&you, 3).await;
    let statuses: Vec<_> = three.steps.iter().map(|s| s.status).collect();
    assert_eq!(statuses, [StepStatus::Unknown, StepStatus::Finished]);
}
