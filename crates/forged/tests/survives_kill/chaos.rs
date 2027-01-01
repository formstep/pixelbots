//! Chaos (spec §18): forged killed at points drawn from a seed while a
//! bot's calls each leave a mark, brought back and the run resumed, until
//! it ends. Some of its calls ask you, and the test says yes. Kills land
//! just after calls were journaled, inside a call (after its mark, before
//! its result), or just after a yes. After the run ends, no mark is there
//! twice, a call that finished left its mark once, a call a kill cut is
//! shown unknown (`pixelbots run show` names its step) and never run again by
//! forged, and no call was asked about twice.

use super::{Forged, WAIT, post, register_and_link, run_detail, scripted_model};
use forge::Client;
use forge_llm::FakeTurn;
use forge_proto::{
    ApprovalInfo, ApprovalListParams, ApprovalResolveParams, ApprovalStatus, Ask, AskTarget,
    GrantScope, RunDetail, RunParams, RunStatus, RunSummary, StepStatus, method,
};
use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;
use tokio::time::timeout;

/// The calls the bot makes, each leaving the mark `t<n>`.
const CALLS: usize = 8;

/// The program each call runs, `./add.sh` or, as `./ask.sh`, one the bot
/// asks you about: it leaves its mark, and when the test asks
/// for a kill inside a call (`kill-next`), it says so (`held`) after the
/// mark and waits, so forged is killed before the result is journaled.
pub(super) const ADD: &str = "#!/bin/sh\n\
    echo \"$1\" >> marks.txt\n\
    if rm kill-next 2>/dev/null; then : > held; sleep 3; fi\n\
    echo marked \"$1\"\n";

/// A small generator: the same seed, the same kills.
pub(super) struct Seeded(pub(super) u64);

impl Seeded {
    pub(super) fn below(&mut self, n: u64) -> u64 {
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
    /// Just after you say yes to the next ask.
    AfterYes,
}

/// How waiting for a kill point came out.
enum Came {
    /// At the point, and whether you said yes on the way.
    Point {
        yes: bool,
    },
    Ended(RunStatus),
}

/// A factory whose developer may run `./add.sh` (and asks to run
/// `./ask.sh`) and is never stopped by its budget.
pub(super) fn factory_and_program() -> tempfile::TempDir {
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
    for name in ["add.sh", "ask.sh"] {
        std::fs::write(project.join(name), ADD).expect("the program");
        let runs = std::os::unix::fs::PermissionsExt::from_mode(0o755);
        std::fs::set_permissions(project.join(name), runs).expect("it may run");
    }
}

fn script() -> Vec<FakeTurn> {
    let calls = (0..CALLS).map(|n| {
        let program = if n % 3 == 1 { "ask.sh" } else { "add.sh" };
        let command = format!("./{program} t{n}");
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

/// The asks that wait for you.
async fn waiting_asks(you: &Client) -> Vec<ApprovalInfo> {
    let list = ApprovalListParams {
        factory: None,
        all: false,
        limit: 100,
    };
    you.call(method::APPROVAL_LIST, list)
        .await
        .expect("approval.list")
}

/// Say yes, once, to each ask that waits; how many there were.
async fn say_yes(you: &Client) -> usize {
    let waiting = waiting_asks(you).await;
    for ask in &waiting {
        let yes = ApprovalResolveParams {
            factory: None,
            id: ask.id,
            answer: GrantScope::Once,
            command: None,
            words: None,
        };
        let _: serde_json::Value = you.call(method::APPROVAL_RESOLVE, yes).await.expect("yes");
    }
    waiting.len()
}

/// The run's calls that are over: finished, failed or unknown.
fn over(detail: &RunDetail) -> u64 {
    let calls = detail.steps.iter().filter(|s| s.tool.is_some());
    let over = calls.filter(|s| s.status != StepStatus::Started).count();
    u64::try_from(over).unwrap_or(u64::MAX)
}

/// Wait for `kill`'s point in `run`, saying yes to what it asks, or for the
/// run to end.
async fn point(you: &Client, project: &Path, run: u64, kill: Kill) -> Came {
    let from = over(&run_detail(you, run).await);
    if matches!(kill, Kill::Inside) {
        std::fs::write(project.join("kill-next"), "").expect("kill-next");
    }
    let mut yes = false;
    let came = timeout(WAIT, async {
        loop {
            yes |= say_yes(you).await > 0;
            if yes && matches!(kill, Kill::AfterYes) {
                return Came::Point { yes };
            }
            if matches!(kill, Kill::Inside) && project.join("held").exists() {
                return Came::Point { yes };
            }
            let detail = run_detail(you, run).await;
            if matches!(detail.run.status, RunStatus::Completed | RunStatus::Failed) {
                return Came::Ended(detail.run.status);
            }
            if let Kill::After(calls) = kill
                && over(&detail) >= from + calls
            {
                return Came::Point { yes };
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("a kill's point, or the run's end");
    // A kill asked for that no call took stays for no later one.
    let _ = std::fs::remove_file(project.join("kill-next"));
    came
}

/// Run the script to its end with forged killed at `seed`'s points; the
/// kills made.
async fn chaos(seed: u64) -> Vec<Kill> {
    let home = tempfile::tempdir().expect("a home");
    let factory = factory_and_program();
    let (_fake, socket) = scripted_model(home.path(), script());
    let vars = [("FORGE_FAKE_MODEL", socket.as_str())];
    let mut forged = Forged::start_with(home.path(), &vars).await;
    let mut you = forged.client().await;
    let project = register_and_link(&you, factory.path()).await;
    the_program(project.path());
    let run = post(&you, "@developer mark them all").await;
    let mut rng = Seeded(seed);
    let mut kills = Vec::new();
    loop {
        let kill = match rng.below(4) {
            0 => Kill::Inside,
            1 => Kill::AfterYes,
            _ => Kill::After(1 + rng.below(2)),
        };
        let yes = match point(&you, project.path(), run, kill).await {
            Came::Point { yes } => yes,
            Came::Ended(status) => {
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
        };
        drop(you);
        forged.kill();
        kills.push(kill);
        let _ = std::fs::remove_file(project.path().join("held"));
        forged = Forged::start_with(home.path(), &vars).await;
        you = forged.client().await;
        let status = run_detail(&you, run).await.run.status;
        let said = format!("seed {seed}, kills {kills:?}");
        // A run cut in a command waits for you. One that waited on an ask
        // still does, or goes on by itself once you said yes; nothing else
        // goes on by itself. It may also have ended between the point and
        // the kill.
        let asked = || async { !waiting_asks(&you).await.is_empty() };
        match status {
            RunStatus::Completed => break,
            RunStatus::Interrupted if matches!(kill, Kill::Inside) => {
                shows_the_cut_step(&you, project.path(), run, &said).await;
            }
            RunStatus::Interrupted => {}
            _ if matches!(kill, Kill::Inside) => panic!("{status:?} after a cut command: {said}"),
            RunStatus::Waiting | RunStatus::Queued | RunStatus::Running if yes || asked().await => {
                continue;
            }
            other => panic!("{other:?} with no yes and no ask: {said}"),
        }
        let resumed: RunSummary = you
            .call(method::RUN_RESUME, RunParams { factory: None, run })
            .await
            .expect("resume");
        assert_eq!(resumed.status, RunStatus::Queued, "seed {seed}");
    }
    checked(&you, project.path(), run, seed, &kills).await;
    kills
}

/// After a kill inside a call, `pixelbots run show` names that call's step as
/// one whose outcome is unknown, in the words the model is told (spec §7.4,
/// §20 criterion 9).
async fn shows_the_cut_step(you: &Client, project: &Path, run: u64, said: &str) {
    let marks = std::fs::read_to_string(project.join("marks.txt")).expect("the marks");
    let cut = marks.lines().last().expect("the cut call's mark");
    let detail = run_detail(you, run).await;
    let step = detail
        .steps
        .iter()
        .rev()
        .find(|s| {
            s.summary
                .as_deref()
                .is_some_and(|t| t.split_whitespace().any(|w| w == cut))
        })
        .unwrap_or_else(|| panic!("the step of {cut}: {said}"));
    let shown = forge::runs::shown(&detail);
    let named = shown
        .iter()
        .find_map(|l| l.strip_prefix("  ! outcome unknown for "))
        .unwrap_or_else(|| panic!("no unknown outcome shown: {shown:#?}, {said}"));
    let (steps, why) = named.split_once(": ").expect("the steps, then why");
    let n = step.n.to_string();
    let listed = steps
        .strip_prefix("steps ")
        .or_else(|| steps.strip_prefix("step "))
        .unwrap_or_else(|| panic!("{named:?}: {said}"));
    assert!(
        listed.split(", ").any(|s| s == n),
        "step {n} ({cut}) named in {named:?}: {said}"
    );
    assert!(
        [
            "Pixelbots stopped while this was running; check the state before retrying",
            "Pixelbots stopped while these were running; check the state before retrying",
        ]
        .contains(&why),
        "{named:?}: {said}"
    );
    assert_eq!(
        shown.last().map(String::as_str),
        Some(format!("  resume with `pixelbots run resume {run}`").as_str()),
        "{said}"
    );
}

/// After the run ended: no mark twice, a finished call's mark once, no call
/// run again or asked about twice, and each kill inside a call left a step
/// unknown.
async fn checked(you: &Client, project: &Path, run: u64, seed: u64, kills: &[Kill]) {
    let marks = std::fs::read_to_string(project.join("marks.txt")).unwrap_or_default();
    let mut left: BTreeMap<&str, usize> = BTreeMap::new();
    for mark in marks.lines() {
        *left.entry(mark).or_default() += 1;
    }
    let said = format!("seed {seed}, kills {kills:?}, marks {left:?}");
    assert!(left.values().all(|n| *n == 1), "a mark twice: {said}");
    let detail = run_detail(you, run).await;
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
    let all = ApprovalListParams {
        factory: None,
        all: true,
        limit: 100,
    };
    let asks: Vec<ApprovalInfo> = you.call(method::APPROVAL_LIST, all).await.expect("all");
    let mut asked: Vec<&str> = Vec::new();
    for ask in &asks {
        let Ask::Permission(p) = &ask.ask else {
            panic!("only commands are asked about: {ask:?}");
        };
        let AskTarget::Command { line, .. } = &p.target else {
            panic!("only commands are asked about: {ask:?}");
        };
        assert_eq!(ask.status, ApprovalStatus::Approved, "{line}: {said}");
        asked.push(line);
    }
    let mut once = asked.clone();
    once.sort_unstable();
    once.dedup();
    assert_eq!(once.len(), asked.len(), "asked twice: {asked:?}, {said}");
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
}

#[tokio::test(flavor = "multi_thread")]
async fn killed_at_seeded_points_no_call_runs_twice() {
    let mut kills = Vec::new();
    for seed in [0x5eed_0001, 0x5eed_0002, 0x5eed_0003, 0x5eed_0004] {
        kills.extend(chaos(seed).await);
    }
    assert!(kills.len() >= 12, "the seeds kill often enough: {kills:?}");
    let kinds = [Kill::Inside, Kill::AfterYes, Kill::After(1)];
    let each = kinds.map(|k| {
        kills
            .iter()
            .any(|kill| std::mem::discriminant(kill) == std::mem::discriminant(&k))
    });
    assert_eq!(each, [true; 3], "each kind of kill: {kills:?}");
}

/// Many more seeds: `cargo test -p forged --test survives_kill -- --ignored chaos_soak`.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "a long soak"]
async fn chaos_soak() {
    for seed in 1..=200 {
        chaos(seed * 0x9e37_79b9).await;
    }
}
