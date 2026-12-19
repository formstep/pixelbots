//! Chaos (spec §18): forged killed at points drawn from a seed while a
//! bot's calls each leave a mark, brought back and the run resumed, until
//! it ends. Some kills land just after a call was journaled, some inside a
//! call, after its mark and before its result. After the run ends, no mark
//! is there twice, a call that finished left its mark once, and a call a
//! kill cut is shown unknown, never run again by forged.

use super::{Forged, WAIT, post, register_and_link, run_detail, scripted_model, subscribe};
use forge::Client;
use forge_llm::FakeTurn;
use forge_proto::{
    EventRecord, Notification, RunParams, RunStatus, RunSummary, StepStatus, method, notify,
};
use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::timeout;

/// The calls the bot makes, each leaving the mark `t<n>`.
const CALLS: usize = 8;

/// The program each call runs: it leaves its mark, and when the test asks
/// for a kill inside a call (`kill-next`), it says so (`held`) after the
/// mark and waits, so forged is killed before the result is journaled.
const ADD: &str = "#!/bin/sh\n\
    echo \"$1\" >> marks.txt\n\
    if rm kill-next 2>/dev/null; then : > held; sleep 3; fi\n\
    echo marked \"$1\"\n";

/// A small generator: the same seed, the same kills.
struct Seeded(u64);

impl Seeded {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }
}

/// Where a kill lands.
#[derive(Debug, Clone, Copy)]
enum Kill {
    /// Just after this many more calls were journaled.
    After(u64),
    /// Inside the next call, after its mark.
    Inside,
}

/// How waiting for a kill point came out.
enum Came {
    Point,
    Ended(RunStatus),
}

/// A factory whose developer may run `./add.sh` and is never stopped by
/// its budget, and a project holding the program.
fn factory_and_program() -> tempfile::TempDir {
    let factory = forge_testkit::temp_factory();
    let bot = factory.path().join("bots/developer/bot.toml");
    let mut toml = std::fs::read_to_string(&bot).expect("bot.toml");
    toml.push_str(
        "\n[permissions]\ncommands = [{ rule = \"./add.sh …\", mode = \"always\" }]\n\
         [budgets]\ntokens = 100000000\n",
    );
    std::fs::write(&bot, toml).expect("bot.toml written");
    factory
}

fn the_program(project: &Path) {
    std::fs::write(project.join("add.sh"), ADD).expect("add.sh");
    let runs = std::os::unix::fs::PermissionsExt::from_mode(0o755);
    std::fs::set_permissions(project.join("add.sh"), runs).expect("it may run");
}

fn script() -> Vec<FakeTurn> {
    let calls = (0..CALLS).map(|n| {
        let command = format!("./add.sh t{n}");
        FakeTurn::call(
            "",
            "run_command",
            &serde_json::json!({ "command": command }),
        )
    });
    // A request the kills left over gets a last word too.
    calls
        .chain(std::iter::repeat_with(|| FakeTurn::text("Done.")).take(CALLS))
        .collect()
}

/// Wait for `kill`'s point in `run`, or for the run to end.
async fn point(
    you: &Client,
    notes: &mut UnboundedReceiver<Notification>,
    project: &Path,
    run: u64,
    kill: Kill,
) -> Came {
    let ended = |e: &EventRecord| match e.kind.as_str() {
        "run.completed" => Some(RunStatus::Completed),
        "run.failed" => Some(RunStatus::Failed),
        _ => None,
    };
    match kill {
        Kill::After(calls) => {
            let mut left = calls;
            timeout(WAIT, async {
                loop {
                    let n = notes.recv().await.expect("notification");
                    if n.method != notify::EVENT {
                        continue;
                    }
                    // The run is the only one.
                    let e: EventRecord = serde_json::from_value(n.params).expect("an event");
                    if let Some(status) = ended(&e) {
                        return Came::Ended(status);
                    }
                    if e.kind == "tool.called" {
                        left -= 1;
                        if left == 0 {
                            return Came::Point;
                        }
                    }
                }
            })
            .await
            .expect("a call journaled, or the run's end")
        }
        Kill::Inside => {
            std::fs::write(project.join("kill-next"), "").expect("kill-next");
            let came = timeout(WAIT, async {
                loop {
                    if project.join("held").exists() {
                        return Came::Point;
                    }
                    let status = run_detail(you, run).await.run.status;
                    if matches!(status, RunStatus::Completed | RunStatus::Failed) {
                        return Came::Ended(status);
                    }
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            })
            .await
            .expect("a call held, or the run's end");
            // A kill asked for that no call took stays for no later one.
            let _ = std::fs::remove_file(project.join("kill-next"));
            came
        }
    }
}

/// Run the script to its end with forged killed at `seed`'s points; the
/// kills made.
async fn chaos(seed: u64) -> usize {
    let home = tempfile::tempdir().expect("a home");
    let factory = factory_and_program();
    let (_fake, socket) = scripted_model(home.path(), script());
    let vars = [("FORGE_FAKE_MODEL", socket.as_str())];
    let mut forged = Forged::start_with(home.path(), &vars).await;
    let mut you = forged.client().await;
    let project = register_and_link(&you, factory.path()).await;
    the_program(project.path());
    let mut notes = subscribe(&mut you).await;
    let run = post(&you, "@developer mark them all").await;
    let mut rng = Seeded(seed);
    let mut kills = Vec::new();
    loop {
        let kill = if rng.below(3) == 0 {
            Kill::Inside
        } else {
            Kill::After(1 + rng.below(2))
        };
        if let Came::Ended(status) = point(&you, &mut notes, project.path(), run, kill).await {
            let detail = run_detail(&you, run).await;
            assert_eq!(
                status,
                RunStatus::Completed,
                "seed {seed}, kills {kills:?}: {:?}, steps {:?}",
                detail.run.error,
                detail
                    .steps
                    .iter()
                    .map(|s| (&s.summary, s.status))
                    .collect::<Vec<_>>()
            );
            break;
        }
        drop((you, notes));
        forged.kill();
        kills.push(kill);
        let _ = std::fs::remove_file(project.path().join("held"));
        forged = Forged::start_with(home.path(), &vars).await;
        you = forged.client().await;
        notes = subscribe(&mut you).await;
        let status = run_detail(&you, run).await.run.status;
        // It may have ended between the point and the kill.
        if status == RunStatus::Completed {
            break;
        }
        assert_eq!(
            status,
            RunStatus::Interrupted,
            "seed {seed}, kills {kills:?}"
        );
        let resumed: RunSummary = you
            .call(method::RUN_RESUME, RunParams { factory: None, run })
            .await
            .expect("resume");
        assert_eq!(resumed.status, RunStatus::Queued, "seed {seed}");
    }
    let marks = std::fs::read_to_string(project.path().join("marks.txt")).unwrap_or_default();
    let mut left: BTreeMap<&str, usize> = BTreeMap::new();
    for mark in marks.lines() {
        *left.entry(mark).or_default() += 1;
    }
    let said = format!("seed {seed}, kills {kills:?}, marks {left:?}");
    assert!(left.values().all(|n| *n == 1), "a mark twice: {said}");
    let detail = run_detail(&you, run).await;
    let mut ran = Vec::new();
    for step in detail
        .steps
        .iter()
        .filter(|s| s.tool.as_deref() == Some("run_command"))
    {
        let summary = step.summary.as_deref().unwrap_or_default();
        let mark = summary
            .split_whitespace()
            .find(|w| w.starts_with('t') && w[1..].parse::<usize>().is_ok())
            .unwrap_or_else(|| panic!("a call's mark in {summary:?}: {said}"));
        ran.push(mark.to_string());
        match step.status {
            StepStatus::Finished => {
                assert_eq!(left.get(mark), Some(&1), "{mark} finished: {said}");
            }
            StepStatus::Unknown => {}
            other => panic!("{mark} is {other:?}: {said}"),
        }
    }
    let mut once = ran.clone();
    once.sort();
    once.dedup();
    assert_eq!(once.len(), ran.len(), "a call run again: {ran:?}, {said}");
    let inside = kills.iter().filter(|k| matches!(k, Kill::Inside)).count();
    let unknown = detail
        .steps
        .iter()
        .filter(|s| s.status == StepStatus::Unknown && s.tool.is_some())
        .count();
    assert!(
        unknown >= inside,
        "each kill inside a call left it unknown: {said}"
    );
    kills.len()
}

#[tokio::test(flavor = "multi_thread")]
async fn killed_at_seeded_points_no_call_runs_twice() {
    let mut kills = 0;
    for seed in [0x5eed_0001, 0x5eed_0002, 0x5eed_0003, 0x5eed_0004] {
        kills += chaos(seed).await;
    }
    assert!(kills >= 12, "the seeds kill often enough: {kills}");
}

/// Many more seeds: `cargo test -p forged --test survives_kill -- --ignored chaos_soak`.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "a long soak"]
async fn chaos_soak() {
    for seed in 1..=200 {
        chaos(seed * 0x9e37_79b9).await;
    }
}
