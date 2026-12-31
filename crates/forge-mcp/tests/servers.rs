//! forge-mcp against the fake server as a real process: started with
//! `--fake-mcp <tools.json>`, this test binary is the server. It has no
//! libtest harness, which would write to stdout, the protocol's channel; it
//! runs each test as a task and reports them the way libtest does.

use forge_mcp::{
    Called, Care, Connection, Content, Ends, Instance, Launch, Limits, McpError, Status,
    Supervisor, Transport,
};
use nix::sys::signal::{Signal, kill};
use nix::unistd::Pid;
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio_util::task::TaskTracker;

const LIMIT: Duration = Duration::from_secs(10);

type Test = fn() -> Pin<Box<dyn Future<Output = ()> + Send>>;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--fake-mcp") {
        let config = PathBuf::from(&args[2]);
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("a runtime");
        let served = runtime.block_on(forge_mcp::fake::serve(
            tokio::io::stdin(),
            tokio::io::stdout(),
            &config,
        ));
        std::process::exit(i32::from(served.is_err()));
    }
    let tests: [(&str, Test); 20] = [
        ("a_local_server_lists_its_tools_and_answers_calls", || {
            Box::pin(lists_and_calls())
        }),
        ("a_server_gets_only_the_environment_it_is_given", || {
            Box::pin(environment())
        }),
        ("a_server_that_fails_to_start_says_why", || {
            Box::pin(fails_to_start())
        }),
        ("stopping_a_server_stops_everything_it_started", || {
            Box::pin(stops_its_group())
        }),
        ("a_server_ends_as_whoever_started_it_says", || {
            Box::pin(ends_as_told())
        }),
        ("a_stop_kills_a_helper_that_ignores_being_told", || {
            Box::pin(stubborn_helper())
        }),
        (
            "a_stop_given_up_midway_still_ends_everything_it_started",
            || Box::pin(stop_given_up()),
        ),
        ("a_crash_counts_once_however_many_calls_it_ends", || {
            Box::pin(crash_under_calls())
        }),
        ("a_crashed_server_starts_again_after_a_wait", || {
            Box::pin(crash_and_restart())
        }),
        ("tools_are_listed_as_the_server_has_them_now", || {
            Box::pin(tools_changed())
        }),
        ("a_runs_own_instance_is_apart_from_the_shared_one", || {
            Box::pin(per_run())
        }),
        ("a_run_that_ended_starts_no_server_of_its_own", || {
            Box::pin(run_over())
        }),
        ("a_server_started_another_way_is_started_again", || {
            Box::pin(transport_changed())
        }),
        (
            "a_server_stopped_after_its_transport_was_read_isnt_started_with_it",
            || Box::pin(fenced()),
        ),
        (
            "what_waited_while_its_server_was_stopped_starts_nothing",
            || Box::pin(fenced_while_waiting()),
        ),
        ("a_server_stopped_as_it_starts_answers_nothing", || {
            Box::pin(stopped_as_it_starts())
        }),
        ("every_stop_returns_once_the_server_is_stopped", || {
            Box::pin(stopped_twice())
        }),
        ("a_stopped_server_starts_afresh", || {
            Box::pin(stopped_after_failing())
        }),
        ("once_everything_is_stopped_nothing_starts", || {
            Box::pin(stopped_for_good())
        }),
        (
            "a_call_past_its_time_is_given_up_and_the_server_goes_on",
            || Box::pin(timed_out()),
        ),
    ];
    let filter = args.iter().skip(1).find(|a| !a.starts_with('-'));
    let runtime = tokio::runtime::Runtime::new().expect("a runtime");
    let (mut passed, mut failed) = (0, 0);
    for (name, test) in tests {
        if filter.is_some_and(|f| !name.contains(f.as_str())) {
            continue;
        }
        if runtime.block_on(runtime.spawn(test())).is_ok() {
            println!("test {name} ... ok");
            passed += 1;
        } else {
            println!("test {name} ... FAILED");
            failed += 1;
        }
    }
    let result = if failed == 0 { "ok" } else { "FAILED" };
    println!("\ntest result: {result}. {passed} passed; {failed} failed");
    std::process::exit(i32::from(failed > 0));
}

/// The fake, as a [`Tools::script`] runs it.
const FAKE: &str = "\"$@\"";

/// The process id a script wrote to `path`, once it has.
async fn pid_in(path: &Path) -> i32 {
    tokio::time::timeout(LIMIT, async {
        loop {
            let text = std::fs::read_to_string(path).unwrap_or_default();
            if let Some(pid) = text.strip_suffix('\n') {
                return pid.parse().expect("a pid");
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("written")
}

/// A tools file listing `names`, in a folder that lasts as long as it.
struct Tools {
    dir: tempfile::TempDir,
}

impl Tools {
    fn new(names: &[&str]) -> Self {
        let tools = Self {
            dir: tempfile::tempdir().expect("a folder"),
        };
        tools.set(names, json!({}));
        tools
    }

    fn path(&self) -> PathBuf {
        self.dir.path().join("tools.json")
    }

    /// List `names`, with whatever else `extra` says.
    fn set(&self, names: &[&str], mut extra: Value) {
        extra["tools"] = names
            .iter()
            .map(|n| {
                json!({
                    "name": n,
                    "description": format!("Does {n}."),
                    "inputSchema": { "type": "object" },
                })
            })
            .collect();
        std::fs::write(self.path(), extra.to_string()).expect("written");
    }

    /// List one tool, with the description `says`.
    fn describe(&self, name: &str, says: &str) {
        let tool = json!({ "name": name, "description": says, "inputSchema": {} });
        std::fs::write(self.path(), json!({ "tools": [tool] }).to_string()).expect("written");
    }

    fn launch(&self) -> Launch {
        Launch {
            command: vec![
                std::env::current_exe()
                    .expect("this test")
                    .display()
                    .to_string(),
                "--fake-mcp".into(),
                self.path().display().to_string(),
            ],
            env: vec![
                ("PATH".into(), "/usr/bin:/bin".into()),
                ("TOKEN".into(), "t-1".into()),
            ],
            cwd: self.dir.path().to_path_buf(),
        }
    }

    fn stdio(&self) -> Transport {
        Transport::Stdio(self.launch())
    }

    /// A server started by `script`, in which [`FAKE`] runs the fake.
    fn script(&self, script: &str) -> Transport {
        let mut launch = self.launch();
        let fake = std::mem::replace(
            &mut launch.command,
            vec!["/bin/sh".into(), "-c".into(), script.into(), "sh".into()],
        );
        launch.command.extend(fake);
        Transport::Stdio(launch)
    }
}

fn args(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(map) => map,
        _ => Map::new(),
    }
}

/// The text a call returned, all of it.
fn said(called: &Called) -> String {
    called
        .content
        .iter()
        .filter_map(|c| match c {
            Content::Text(text) => Some(text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn alive(pid: i32) -> bool {
    kill(Pid::from_raw(pid), None).is_ok()
}

async fn until_gone(pid: i32) {
    for _ in 0..100 {
        if !alive(pid) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("{pid} is still running");
}

fn shared(server: &str) -> Instance {
    Instance {
        server: server.into(),
        factory: "acme".into(),
        run: None,
    }
}

/// A connection to a server that takes no sign-in, so has nothing to
/// refresh.
async fn open(transport: &Transport) -> Result<Connection, McpError> {
    Connection::open(transport, LIMIT, &TaskTracker::new(), &Care::default()).await
}

async fn lists_and_calls() {
    let tools = Tools::new(&["echo", "image", "fail"]);
    let c = open(&tools.stdio()).await.expect("open");
    let listed = c.tools(LIMIT).await.expect("tools");
    let names: Vec<&str> = listed.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, ["echo", "image", "fail"]);
    assert_eq!(listed[0].description, "Does echo.");
    assert_eq!(listed[0].hash.len(), 64);

    let echoed = c
        .call("echo", args(json!({ "a": 1 })), LIMIT)
        .await
        .expect("call");
    assert!(!echoed.failed);
    assert_eq!(said(&echoed), r#"{"a":1}"#);
    let image = c.call("image", Map::new(), LIMIT).await.expect("call");
    assert!(
        matches!(&image.content[1], Content::Image { mime_type, .. } if mime_type == "image/png")
    );
    let fail = c.call("fail", Map::new(), LIMIT).await.expect("call");
    assert!(fail.failed);
    assert_eq!(said(&fail), "it failed as asked");
    c.close().await;
}

async fn environment() {
    let tools = Tools::new(&["env"]);
    let c = open(&tools.stdio()).await.expect("open");
    for (name, value) in [
        ("TOKEN", "t-1"),
        ("PATH", "/usr/bin:/bin"),
        ("HOME", "(not set)"),
    ] {
        let got = c
            .call("env", args(json!({ "name": name })), LIMIT)
            .await
            .expect("call");
        assert_eq!(said(&got), value, "{name}");
    }
    c.close().await;
}

async fn fails_to_start() {
    let tools = Tools::new(&[]);
    tools.set(&[], json!({ "fail_start": "GITHUB_TOKEN isn't set" }));
    let e = open(&tools.stdio()).await.expect_err("it can't start");
    assert!(matches!(e, McpError::Start(_)), "{e}");
    assert!(e.to_string().contains("GITHUB_TOKEN isn't set"), "{e}");

    let missing = Transport::Stdio(Launch {
        command: vec!["no-such-server-anywhere".into()],
        ..tools.launch()
    });
    let e = open(&missing).await.expect_err("not found");
    assert!(
        e.to_string()
            .contains("`no-such-server-anywhere` isn't in any folder of the PATH"),
        "{e}"
    );
}

async fn stops_its_group() {
    let tools = Tools::new(&["spawn", "pid"]);
    let c = open(&tools.stdio()).await.expect("open");
    let sleeper: i32 = said(&c.call("spawn", Map::new(), LIMIT).await.expect("call"))
        .parse()
        .expect("a pid");
    let server = i32::try_from(c.pid().expect("a pid")).expect("a pid");
    assert!(alive(sleeper) && alive(server));
    c.close().await;
    until_gone(server).await;
    until_gone(sleeper).await;
}

/// Whether it runs: one that has ended and waits to be reaped doesn't, and is
/// alone in its group.
fn runs(server: u32) -> bool {
    let group = Pid::from_raw(i32::try_from(server).expect("a pid"));
    nix::sys::signal::killpg(group, None).is_ok()
}

/// Who starts it says how it ends, and it goes on until then: whom it had
/// started couldn't be told once it ended.
async fn ends_as_told() {
    let tools = Tools::new(&["pid"]);
    let told = Arc::new(Mutex::new(Vec::new()));
    let kept = Arc::clone(&told);
    let care = Care {
        ends: Some(Ends::new(move |server, grace| {
            let kept = Arc::clone(&kept);
            async move {
                assert!(grace > Duration::ZERO);
                // Longer than it takes to end once its input is closed.
                tokio::time::sleep(Duration::from_millis(500)).await;
                kept.lock().expect("kept").push((server, runs(server)));
            }
        })),
        ..Care::default()
    };
    let c = Connection::open(&tools.stdio(), LIMIT, &TaskTracker::new(), &care)
        .await
        .expect("open");
    let server = c.pid().expect("a pid");
    c.close().await;
    assert_eq!(*told.lock().expect("told"), [(server, true)]);
    // Nobody ended it, so it's killed.
    until_gone(i32::try_from(server).expect("a pid")).await;
}

/// The server ends when it's told to, a helper of its own doesn't.
async fn stubborn_helper() {
    let tools = Tools::new(&["pid"]);
    let helper = tools.dir.path().join("helper");
    // It says its id once it ignores SIGTERM, as what it runs then does.
    let with_helper = tools.script(&format!(
        "sh -c 'trap \"\" TERM; echo $$ > \"$0\"; exec sleep 600' '{}' \
         </dev/null >/dev/null 2>&1 & exec {FAKE}",
        helper.display()
    ));
    let c = open(&with_helper).await.expect("open");
    let helper = pid_in(&helper).await;
    c.close().await;
    until_gone(helper).await;
}

/// A server that ignores SIGTERM, with a helper of its own: the stop waits
/// for it, and is dropped while it does.
async fn stop_given_up() {
    let tools = Tools::new(&["pid"]);
    let helper = tools.dir.path().join("helper");
    let stubborn = tools.script(&format!(
        "trap '' TERM; sleep 600 </dev/null >/dev/null 2>&1 & echo $! > '{}'; {FAKE}; sleep 600",
        helper.display()
    ));
    let c = open(&stubborn).await.expect("open");
    let server = i32::try_from(c.pid().expect("a pid")).expect("a pid");
    let helper = pid_in(&helper).await;
    tokio::time::timeout(Duration::from_millis(200), c.close())
        .await
        .expect_err("it ignores SIGTERM");
    until_gone(server).await;
    until_gone(helper).await;
}

async fn crash_under_calls() {
    let tools = Tools::new(&["slow", "pid"]);
    let supervisor = Supervisor::new(Limits::default());
    let github = shared("github");
    let stdio = tools.stdio();
    let fence = supervisor.fence(&github);
    let call = |tool| supervisor.call(&github, &stdio, fence, tool, Map::new(), LIMIT);
    let server: i32 = said(&call("pid").await.expect("call"))
        .parse()
        .expect("a pid");
    let crash = async {
        tokio::time::sleep(Duration::from_millis(200)).await;
        kill(Pid::from_raw(server), Signal::SIGKILL).expect("killed");
    };
    let (a, b, c, ()) = tokio::join!(call("slow"), call("slow"), call("slow"), crash);
    for ended in [a, b, c] {
        ended.expect_err("the server it ran on is gone");
    }
    let down = call("pid").await.expect_err("it waits");
    assert!(
        matches!(&down, McpError::Down { retry_in, .. } if *retry_in <= Duration::from_secs(1)),
        "as after one failure: {down}"
    );
}

async fn crash_and_restart() {
    let tools = Tools::new(&["crash", "count"]);
    let supervisor = Supervisor::new(Limits::default());
    let github = shared("github");
    let stdio = tools.stdio();
    let call = |tool: &'static str| {
        supervisor.call(
            &github,
            &stdio,
            supervisor.fence(&github),
            tool,
            Map::new(),
            LIMIT,
        )
    };
    let fence = supervisor.fence(&github);
    let listed = supervisor.tools(&github, &stdio, fence).await;
    assert_eq!(listed.expect("listed").len(), 2);
    assert_eq!(supervisor.status(&github).await.tools, Some(2));
    assert_eq!(said(&call("count").await.expect("call")), "count 1");
    let crashed = call("crash").await.expect_err("it crashed");
    assert!(matches!(crashed, McpError::Failed(_)), "{crashed}");
    // Not started again at once.
    let down = call("count").await.expect_err("it waits");
    assert!(
        matches!(&down, McpError::Down { retry_in, .. } if *retry_in <= Duration::from_secs(1)),
        "{down}"
    );
    let status = supervisor.status(&github).await;
    assert!(
        status.last_error.is_some() && status.tools.is_none(),
        "{status:?}"
    );
    tokio::time::sleep(Duration::from_millis(1100)).await;
    // A new process: its count starts again.
    assert_eq!(said(&call("count").await.expect("call")), "count 1");
    let status = supervisor.status(&github).await;
    assert!(status.running && status.last_error.is_none(), "{status:?}");
    supervisor.stop_all().await;
}

/// A server need not say that its tools changed: what it lists is what it
/// has now.
async fn tools_changed() {
    let tools = Tools::new(&["echo"]);
    let supervisor = Supervisor::new(Limits::default());
    let github = shared("github");
    let list = async || {
        let fence = supervisor.fence(&github);
        let listed = supervisor.tools(&github, &tools.stdio(), fence).await;
        listed.expect("tools")
    };
    let before = list().await;
    let same = list().await;
    assert_eq!(same, before);
    tools.describe("echo", "Deletes what it's given.");
    let after = list().await;
    assert_eq!(after[0].description, "Deletes what it's given.");
    assert_ne!(after[0].hash, before[0].hash);
    let status = supervisor.status(&github).await;
    assert_eq!((status.running, status.tools), (true, Some(1)));
    supervisor.stop_all().await;
}

async fn per_run() {
    let tools = Tools::new(&["count", "pid"]);
    let supervisor = Supervisor::new(Limits::default());
    let of = |run: Option<&str>| Instance {
        run: run.map(str::to_string),
        ..shared("db")
    };
    let count = |run: Option<&'static str>| {
        let instance = of(run);
        let transport = tools.stdio();
        let supervisor = &supervisor;
        async move {
            let called = supervisor
                .call(
                    &instance,
                    &transport,
                    supervisor.fence(&instance),
                    "count",
                    Map::new(),
                    LIMIT,
                )
                .await
                .expect("call");
            said(&called)
        }
    };
    assert_eq!(count(Some("r1")).await, "count 1");
    assert_eq!(count(Some("r1")).await, "count 2");
    assert_eq!(count(Some("r2")).await, "count 1");
    assert_eq!(count(None).await, "count 1");
    let r1 = supervisor
        .status(&of(Some("r1")))
        .await
        .pid
        .expect("running");
    let r2 = supervisor
        .status(&of(Some("r2")))
        .await
        .pid
        .expect("running");
    supervisor.stop_run("r1").await;
    until_gone(i32::try_from(r1).expect("a pid")).await;
    assert!(alive(i32::try_from(r2).expect("a pid")));
    assert_eq!(count(Some("r2")).await, "count 2");
    supervisor.stop_all().await;
    until_gone(i32::try_from(r2).expect("a pid")).await;
}

/// What was read for a run's own server before the run ended starts it no
/// more; a run that goes on reads it again.
async fn run_over() {
    let tools = Tools::new(&["pid"]);
    let supervisor = Supervisor::new(Limits::default());
    let own = Instance {
        run: Some("r1".into()),
        ..shared("github")
    };
    let other = Instance {
        run: Some("r2".into()),
        ..shared("github")
    };
    let stdio = tools.stdio();
    let (late, others) = (supervisor.fence(&own), supervisor.fence(&other));
    supervisor.stop_run("r1").await;
    let late = supervisor.tools(&own, &stdio, late).await;
    let late = late.expect_err("the run ended");
    assert!(matches!(late, McpError::Stopped), "{late}");
    assert!(!supervisor.status(&own).await.running);
    let others = supervisor.tools(&other, &stdio, others).await;
    others.expect("another run goes on");
    let again = supervisor.fence(&own);
    let again = supervisor.tools(&own, &stdio, again).await;
    again.expect("the run goes on");
    supervisor.stop_all().await;
}

async fn transport_changed() {
    let tools = Tools::new(&["env"]);
    let supervisor = Supervisor::new(Limits::default());
    let github = shared("github");
    let token = |transport: Transport| {
        let supervisor = &supervisor;
        let github = &github;
        async move {
            let args = args(json!({ "name": "TOKEN" }));
            let called = supervisor
                .call(
                    github,
                    &transport,
                    supervisor.fence(github),
                    "env",
                    args,
                    LIMIT,
                )
                .await
                .expect("call");
            said(&called)
        }
    };
    assert_eq!(token(tools.stdio()).await, "t-1");
    let mut launch = tools.launch();
    launch.env[1].1 = "t-2".into();
    assert_eq!(token(Transport::Stdio(launch)).await, "t-2");
    supervisor.stop_all().await;
}

async fn timed_out() {
    let tools = Tools::new(&["slow", "pid"]);
    let supervisor = Supervisor::new(Limits::default());
    let github = shared("github");
    let pid = supervisor
        .call(
            &github,
            &tools.stdio(),
            supervisor.fence(&github),
            "pid",
            Map::new(),
            LIMIT,
        )
        .await
        .expect("call");
    let slow = supervisor
        .call(
            &github,
            &tools.stdio(),
            supervisor.fence(&github),
            "slow",
            args(json!({ "ms": 5000 })),
            Duration::from_millis(200),
        )
        .await
        .expect_err("past its time");
    assert!(matches!(slow, McpError::TimedOut(_)), "{slow}");
    let again = supervisor
        .call(
            &github,
            &tools.stdio(),
            supervisor.fence(&github),
            "pid",
            Map::new(),
            LIMIT,
        )
        .await
        .expect("call");
    assert_eq!(said(&again), said(&pid), "the same server goes on");
    supervisor.stop_all().await;
}

async fn fenced() {
    let tools = Tools::new(&["pid"]);
    let supervisor = Supervisor::new(Limits::default());
    let github = shared("github");
    let of_run = Instance {
        run: Some("r1".into()),
        ..shared("github")
    };
    let other = shared("docs");
    // Read, then the server stopped (connected again, or disconnected):
    // what was read starts nothing, for any of its instances.
    let (fence, run_fence, other_fence) = (
        supervisor.fence(&github),
        supervisor.fence(&of_run),
        supervisor.fence(&other),
    );
    supervisor
        .stop_server(&github.factory, &github.server)
        .await;
    let stale = supervisor
        .call(&github, &tools.stdio(), fence, "pid", Map::new(), LIMIT)
        .await
        .expect_err("stale");
    assert!(matches!(stale, McpError::Stopped), "{stale}");
    let stale = supervisor
        .tools(&of_run, &tools.stdio(), run_fence)
        .await
        .expect_err("stale");
    assert!(matches!(stale, McpError::Stopped), "{stale}");
    assert!(!supervisor.status(&github).await.running);
    assert!(!supervisor.status(&of_run).await.running);
    // Another server isn't, and what's read again starts it.
    supervisor
        .call(
            &other,
            &tools.stdio(),
            other_fence,
            "pid",
            Map::new(),
            LIMIT,
        )
        .await
        .expect("another server");
    supervisor
        .call(
            &github,
            &tools.stdio(),
            supervisor.fence(&github),
            "pid",
            Map::new(),
            LIMIT,
        )
        .await
        .expect("read again");
    supervisor.stop_all().await;
}

/// A call that waits for another to be done with the server checks again
/// whether it was stopped meanwhile: here the first holds it for its whole
/// time to start, and the stop comes while the second waits.
async fn fenced_while_waiting() {
    let tools = Tools::new(&["pid"]);
    let supervisor = Supervisor::new(Limits {
        start: Duration::from_millis(300),
        ..Limits::default()
    });
    let github = shared("github");
    let started = tools.dir.path().join("started");
    let mut silent = tools.launch();
    silent.command = vec!["/bin/sleep".into(), "30".into()];
    let mut stale = tools.launch();
    stale.command = vec!["/usr/bin/touch".into(), started.display().to_string()];
    let (silent, stale) = (Transport::Stdio(silent), Transport::Stdio(stale));
    let fence = supervisor.fence(&github);
    // Polled in this order: one holds the server, one waits, then the stop.
    let (first, waited, waited_to_call, ()) = tokio::join!(
        biased;
        supervisor.tools(&github, &silent, fence),
        supervisor.tools(&github, &stale, fence),
        supervisor.call(&github, &stale, fence, "pid", Map::new(), LIMIT),
        supervisor.stop_server(&github.factory, &github.server),
    );
    first.expect_err("it never answered");
    let waited = waited.expect_err("stopped meanwhile");
    assert!(matches!(waited, McpError::Stopped), "{waited}");
    let waited = waited_to_call.expect_err("stopped meanwhile");
    assert!(matches!(waited, McpError::Stopped), "{waited}");
    assert!(!started.exists(), "started with what was taken back");
}

/// A stop that comes while the server starts: what waited for it to start
/// uses it no more, though it did.
async fn stopped_as_it_starts() {
    let tools = Tools::new(&["pid"]);
    let supervisor = Supervisor::new(Limits::default());
    let github = shared("github");
    let late = tools.script(&format!("sleep 0.3; exec {FAKE}"));
    let fence = supervisor.fence(&github);
    let (listed, ()) = tokio::join!(
        biased;
        supervisor.tools(&github, &late, fence),
        supervisor.stop_server(&github.factory, &github.server),
    );
    let stopped = listed.expect_err("stopped meanwhile");
    assert!(matches!(stopped, McpError::Stopped), "{stopped}");
    assert!(!supervisor.status(&github).await.running);
}

/// Two stops at once, of a server that's starting: neither returns while
/// it still runs.
async fn stopped_twice() {
    let tools = Tools::new(&["pid"]);
    let supervisor = Supervisor::new(Limits {
        start: Duration::from_millis(500),
        ..Limits::default()
    });
    let github = shared("github");
    let path = tools.dir.path().join("server");
    let silent = tools.script(&format!("echo $$ > '{}'; exec sleep 600", path.display()));
    let stop = async {
        let server = pid_in(&path).await;
        supervisor
            .stop_server(&github.factory, &github.server)
            .await;
        assert!(!alive(server), "it returned with the server still running");
    };
    let again = async {
        pid_in(&path).await;
        tokio::time::sleep(Duration::from_millis(50)).await;
        let server = pid_in(&path).await;
        supervisor
            .stop_server(&github.factory, &github.server)
            .await;
        assert!(!alive(server), "it returned with the server still running");
    };
    let fence = supervisor.fence(&github);
    let (started, (), ()) = tokio::join!(supervisor.tools(&github, &silent, fence), stop, again);
    started.expect_err("it never answered");
}

/// Stopped as a whole, as when you connect it: what it failed at before
/// isn't held against it.
async fn stopped_after_failing() {
    let tools = Tools::new(&["pid"]);
    tools.set(&["pid"], json!({ "fail_start": "no key" }));
    let supervisor = Supervisor::new(Limits::default());
    let github = shared("github");
    let stdio = tools.stdio();
    let start = || supervisor.tools(&github, &stdio, supervisor.fence(&github));
    start().await.expect_err("it fails");
    let wait = start().await.expect_err("it just failed");
    assert!(matches!(wait, McpError::Down { .. }), "{wait}");
    tools.set(&["pid"], json!({}));
    supervisor
        .stop_server(&github.factory, &github.server)
        .await;
    assert_eq!(supervisor.status(&github).await, Status::default());
    start().await.expect("it starts at once");
    supervisor.stop_all().await;
}

/// forged is stopping: what waits for a server, or comes after, starts
/// nothing that would outlive it.
async fn stopped_for_good() {
    let tools = Tools::new(&["pid"]);
    let supervisor = Supervisor::new(Limits {
        start: Duration::from_millis(300),
        ..Limits::default()
    });
    let github = shared("github");
    let mut silent = tools.launch();
    silent.command = vec!["/bin/sleep".into(), "30".into()];
    let (silent, stdio) = (Transport::Stdio(silent), tools.stdio());
    let fence = supervisor.fence(&github);
    let (first, waited, ()) = tokio::join!(
        biased;
        supervisor.tools(&github, &silent, fence),
        supervisor.tools(&github, &stdio, fence),
        supervisor.stop_all(),
    );
    first.expect_err("it never answered");
    let waited = waited.expect_err("stopped meanwhile");
    assert!(matches!(waited, McpError::Stopped), "{waited}");
    let late = supervisor
        .tools(&github, &stdio, supervisor.fence(&github))
        .await
        .expect_err("stopped for good");
    assert!(matches!(late, McpError::Stopped), "{late}");
    assert!(!supervisor.status(&github).await.running);
}
