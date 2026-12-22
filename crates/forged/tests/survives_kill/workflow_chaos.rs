//! Chaos for a workflow run (spec §18, §9.2): forged killed at points a
//! seed picks while four steps on a branch each run a program that leaves
//! a mark in the run's worktree. Kills land just after a call was
//! journaled, inside a call (after its mark, before its result), just as a
//! step's run completes (mostly before the branch has its work), or just
//! as the branch takes a step's commit. After each restart a step's run cut
//! in a command is resumed. When the workflow is done, each step had one
//! attempt and its own run, no commit is on the branch twice, no mark is
//! there twice, and the run said it was done once.

use super::chaos::{ADD, Seeded, factory_and_program};
use super::{Forged, WAIT, register_and_link, run_detail, scripted_model, subscribe};
use forge::Client;
use forge_llm::FakeTurn;
use forge_proto::{
    AttemptStatus, EventRecord, HistoryParams, MessageInfo, Notification, RunParams, RunStatus,
    RunSummary, StepStatus, WorkflowRunInfo, WorkflowRunParams, WorkflowStartParams,
    WorkflowStatus, method, notify,
};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::timeout;

const STEPS: [&str; 4] = ["s1", "s2", "s3", "s4"];

/// Where a kill lands.
#[derive(Debug, Clone, Copy)]
enum Kill {
    /// Just after the next call was journaled.
    AfterCall,
    /// Inside the next call, after its mark.
    Inside,
    /// Just as the next step's run completes; then how far forged had
    /// got with its work.
    AtEnd(Option<Stage>),
    /// Just as the branch takes a step's commit, before the next step.
    AtLand,
}

/// How far forged had got with a step's work when it was killed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    /// The work isn't in a commit yet.
    Unwritten,
    /// It's staged for a commit that isn't on the branch.
    Staged,
    /// The branch has it.
    Landed,
}

/// The stage of the work in `worktree`: changes not staged are work no
/// commit has; staged ones are a commit's that isn't on the branch.
fn stage(worktree: &Path) -> Stage {
    let status = git(worktree, &["status", "--porcelain"]);
    if status.is_empty() {
        Stage::Landed
    } else if status
        .lines()
        .all(|l| !l.starts_with(' ') && !l.starts_with('?'))
    {
        Stage::Staged
    } else {
        Stage::Unwritten
    }
}

enum Came {
    Point,
    Ended(WorkflowStatus),
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = std::process::Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@t"])
        .args(args)
        .current_dir(dir)
        .output()
        .expect("git");
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "git {args:?}: {said}");
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// The factory, with the workflow `chain` of four of the developer's steps.
fn factory() -> tempfile::TempDir {
    let factory = factory_and_program();
    let step =
        |key: &str| format!("\n[[step]]\nkey = \"{key}\"\nkind = \"bot\"\nbot = \"developer\"\n");
    let steps = STEPS.map(step).concat();
    let text = format!("[workflow]\nid = \"chain\"\nversion = 1\nworkspace = \"branch\"\n{steps}");
    forge_testkit::write(factory.path(), "workflows/chain.toml", &text);
    factory
}

/// The project: a repository with the program, and the test's own files
/// ignored, so no step commits them.
fn the_project(project: &Path) {
    std::fs::write(project.join("add.sh"), ADD).expect("add.sh");
    let runs = std::os::unix::fs::PermissionsExt::from_mode(0o755);
    std::fs::set_permissions(project.join("add.sh"), runs).expect("it may run");
    let ignored = "kill-next\nheld\nignored/\n";
    std::fs::write(project.join(".gitignore"), ignored).expect(".gitignore");
    git(project, &["init", "-q", "-b", "main"]);
    git(project, &["add", "."]);
    git(project, &["commit", "-q", "-m", "first"]);
}

/// Each step's run makes one call and says it's done; a request the kills
/// left over gets a last word too.
fn script() -> Vec<FakeTurn> {
    let call = |n: usize| {
        let command = format!("./add.sh w{n}");
        FakeTurn::call(
            "",
            "run_command",
            &serde_json::json!({ "command": command }),
        )
    };
    let steps = (0..STEPS.len()).flat_map(|n| [call(n), FakeTurn::text("Done.")]);
    let spare = std::iter::repeat_with(|| FakeTurn::text("Done.")).take(2 * STEPS.len());
    steps.chain(spare).collect()
}

async fn workflow(you: &Client, number: u64) -> WorkflowRunInfo {
    let get = WorkflowRunParams {
        factory: None,
        number,
    };
    you.call(method::WORKFLOW_GET_RUN, get)
        .await
        .expect("workflow.get_run")
}

/// The worktree of `branch`, once forged has made it. Found by its
/// branch, not its path: git names a folder by its real path, and a
/// temporary folder's may go through a link (macOS's `/var` does).
async fn worktree(project: &Path, branch: &str) -> PathBuf {
    let on = format!("branch refs/heads/{branch}");
    timeout(WAIT, async {
        loop {
            let listed = git(project, &["worktree", "list", "--porcelain"]);
            let mut each = listed.split("\n\n");
            let found = each.find(|w| w.lines().any(|l| l == on));
            if let Some(at) = found.and_then(|w| w.lines().next()?.strip_prefix("worktree ")) {
                return PathBuf::from(at);
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("the run's worktree")
}

/// Wait for `kill`'s point in workflow run `number`, or for it to end.
async fn point(
    you: &Client,
    notes: &mut UnboundedReceiver<Notification>,
    worktree: &Path,
    tip: &Path,
    number: u64,
    kill: Kill,
) -> Came {
    let landed = matches!(kill, Kill::AtLand);
    let from = std::fs::read(tip).ok();
    if matches!(kill, Kill::Inside) {
        std::fs::write(worktree.join("kill-next"), "").expect("kill-next");
    }
    let came = timeout(WAIT, async {
        loop {
            let tick = tokio::time::sleep(Duration::from_millis(if landed { 1 } else { 5 }));
            tokio::select! {
                n = notes.recv() => {
                    let n = n.expect("notification");
                    if n.method != notify::EVENT {
                        continue;
                    }
                    let e: EventRecord = serde_json::from_value(n.params).expect("an event");
                    match (kill, e.kind.as_str()) {
                        (Kill::AfterCall, "tool.called") | (Kill::AtEnd(_), "run.completed") => {
                            return Came::Point;
                        }
                        _ => {}
                    }
                }
                () = tick => {
                    if matches!(kill, Kill::Inside) && worktree.join("held").exists() {
                        return Came::Point;
                    }
                    if landed && std::fs::read(tip).ok() != from {
                        return Came::Point;
                    }
                    let status = workflow(you, number).await.status;
                    if status != WorkflowStatus::Running {
                        return Came::Ended(status);
                    }
                }
            }
        }
    })
    .await
    .expect("a kill's point, or the workflow's end");
    let _ = std::fs::remove_file(worktree.join("kill-next"));
    came
}

/// Run the workflow to its end with forged killed at `seed`'s points; the
/// kills made.
async fn chaos(seed: u64) -> Vec<Kill> {
    let home = tempfile::tempdir().expect("a home");
    let factory = factory();
    let (_fake, socket) = scripted_model(home.path(), script());
    let vars = [("FORGE_FAKE_MODEL", socket.as_str())];
    let mut forged = Forged::start_with(home.path(), &vars).await;
    let mut you = forged.client().await;
    let project = register_and_link(&you, factory.path()).await;
    the_project(project.path());
    let base = git(project.path(), &["rev-parse", "HEAD"]);
    let mut notes = subscribe(&mut you).await;
    let start = WorkflowStartParams {
        factory: None,
        workflow: "chain".into(),
        project: Some("app".into()),
        commit: None,
        channel: None,
        card: None,
    };
    let started: WorkflowRunInfo = you
        .call(method::WORKFLOW_START, start)
        .await
        .expect("it starts");
    let number = started.number;
    let branch = started.branch.as_deref().expect("its branch");
    let worktree = worktree(project.path(), branch).await;
    let tip = project.path().join(".git/refs/heads").join(branch);
    let mut rng = Seeded(seed);
    let mut kills = Vec::new();
    loop {
        let kill = match rng.below(4) {
            0 => Kill::Inside,
            1 => Kill::AtEnd(None),
            2 => Kill::AtLand,
            _ => Kill::AfterCall,
        };
        let came = point(&you, &mut notes, &worktree, &tip, number, kill).await;
        if let Came::Ended(status) = came {
            let run = workflow(&you, number).await;
            assert_eq!(
                status,
                WorkflowStatus::Completed,
                "seed {seed}, kills {kills:?}: {run:#?}"
            );
            break;
        }
        drop((you, notes));
        forged.kill();
        let kill = match kill {
            Kill::AtEnd(_) => Kill::AtEnd(Some(stage(&worktree))),
            kill => kill,
        };
        kills.push(kill);
        let _ = std::fs::remove_file(worktree.join("held"));
        forged = Forged::start_with(home.path(), &vars).await;
        you = forged.client().await;
        notes = subscribe(&mut you).await;
        // A step's run cut in a command waits for you; resume it.
        let run = workflow(&you, number).await;
        let said = format!("seed {seed}, kills {kills:?}: {run:#?}");
        let Some(step_run) = run.attempts.last().and_then(|a| a.run) else {
            continue;
        };
        let status = run_detail(&you, step_run).await.run.status;
        if matches!(kill, Kill::Inside) {
            assert_eq!(status, RunStatus::Interrupted, "{said}");
        }
        if status == RunStatus::Interrupted {
            let params = RunParams {
                factory: None,
                run: step_run,
            };
            let resumed: RunSummary = you.call(method::RUN_RESUME, params).await.expect("resume");
            assert_eq!(resumed.status, RunStatus::Queued, "{said}");
        }
    }
    checked(&you, project.path(), &base, number, seed, &kills).await;
    kills
}

/// The marks the commit of `step` in `range` added.
fn made_by(project: &Path, range: &str, step: &str) -> Vec<String> {
    let subject = format!("--grep=^chain #1: {step}$");
    let added = git(
        project,
        &["log", "-p", &subject, "--format=", range, "--", "marks.txt"],
    );
    let lines = added.lines().filter(|l| !l.starts_with("+++"));
    lines
        .filter_map(|l| l.strip_prefix('+'))
        .map(String::from)
        .collect()
}

/// After the workflow ended: one attempt and one run per step, no commit
/// twice, no mark twice and every finished call's in its step's commit, a call
/// unknown for each kill inside one, and the run said it was done once.
async fn checked(you: &Client, project: &Path, base: &str, number: u64, seed: u64, kills: &[Kill]) {
    let run = workflow(you, number).await;
    let said = format!("seed {seed}, kills {kills:?}");
    let tried: Vec<_> = run
        .attempts
        .iter()
        .map(|a| (a.step.as_str(), a.attempt, a.status))
        .collect();
    let passed = AttemptStatus::Passed;
    let each = STEPS.map(|key| (key, 1, passed));
    assert_eq!(tried, each, "{said}");
    let mut runs: Vec<_> = run.attempts.iter().map(|a| a.run).collect();
    runs.sort_unstable();
    runs.dedup();
    assert_eq!(runs.len(), STEPS.len(), "a run each: {said}");
    let branch = run.branch.as_deref().expect("its branch");
    let range = format!("{base}..{branch}");
    let log = git(project, &["log", "--format=%s", &range]);
    let mut commits: Vec<&str> = log.lines().collect();
    assert!(
        commits.len() <= STEPS.len(),
        "a commit a step at most: {commits:?}, {said}"
    );
    commits.sort_unstable();
    commits.dedup();
    assert_eq!(
        commits.len(),
        log.lines().count(),
        "a commit twice: {log}, {said}"
    );
    let tip = format!("{branch}:marks.txt");
    let marks = git(project, &["show", &tip]);
    let mut once: Vec<&str> = marks.lines().collect();
    once.sort_unstable();
    once.dedup();
    assert_eq!(
        once.len(),
        marks.lines().count(),
        "a mark twice: {marks}, {said}"
    );
    // What each step did is in its own commit, and each kill inside a
    // call left that call unknown.
    let mut unknown = 0;
    for attempt in &run.attempts {
        let step_run = attempt.run.expect("a step's run");
        let detail = run_detail(you, step_run).await;
        unknown += detail
            .steps
            .iter()
            .filter(|s| s.status == StepStatus::Unknown)
            .count();
        let finished = detail
            .steps
            .iter()
            .filter(|s| s.status == StepStatus::Finished);
        let made = made_by(project, &range, &attempt.step);
        for summary in finished.filter_map(|s| s.summary.as_deref()) {
            if let Some(mark) = summary.strip_prefix("run_command ./add.sh ") {
                assert!(
                    made.iter().any(|m| m == mark),
                    "{mark} of step {}'s run #{step_run} isn't in its commit: {marks}, {said}",
                    attempt.step
                );
            }
        }
    }
    let inside = kills.iter().filter(|k| matches!(k, Kill::Inside)).count();
    assert!(
        unknown >= inside,
        "{unknown} unknown steps for {inside} kills inside a call: {said}"
    );

    let history = HistoryParams {
        factory: None,
        channel: run.channel.clone(),
        before: None,
        limit: 200,
    };
    let told: Vec<MessageInfo> = you
        .call(method::CHANNEL_HISTORY, history)
        .await
        .expect("history");
    let done = format!("workflow `chain` #{number} is done.");
    let times = told.iter().filter(|m| m.text == done).count();
    assert_eq!(times, 1, "said it was done: {said}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_workflow_killed_at_seeded_points_does_each_step_once() {
    let mut kills = Vec::new();
    for seed in [0x5eed_0101, 0x5eed_0102, 0x5eed_0103] {
        kills.extend(chaos(seed).await);
    }
    let kinds = [
        Kill::Inside,
        Kill::AtEnd(None),
        Kill::AtLand,
        Kill::AfterCall,
    ];
    let each = kinds.map(|k| {
        let kind = std::mem::discriminant(&k);
        kills
            .iter()
            .any(|kill| std::mem::discriminant(kill) == kind)
    });
    assert_eq!(each, [true; 4], "each kind of kill: {kills:?}");
    let early = |k: &Kill| matches!(k, Kill::AtEnd(Some(Stage::Unwritten | Stage::Staged)));
    let before = kills.iter().any(early);
    assert!(
        before,
        "a kill before the branch had a step's work: {kills:?}"
    );
}

/// Many more seeds: `cargo test -p forged --test survives_kill -- --ignored workflow_chaos_soak`.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "a long soak"]
async fn workflow_chaos_soak() {
    for seed in 1..=100 {
        chaos(seed * 0x9e37_79b9).await;
    }
}

/// A check whose command, the first time, starts a child that sleeps
/// `secs` and writes its pid to `ignored/pid`; once `ignored/go` is there,
/// it passes.
fn waits(secs: u64) -> String {
    let wait = format!("mkdir -p ignored; sleep {secs} & echo $! > ignored/pid; wait");
    format!("[\"sh -c 'test -f ignored/go && exit 0; {wait}'\"]")
}

/// Kill forged while the check after one bot step runs its command, let
/// the command pass, and start forged again: the run once it's done, the
/// pid of the first run's child, and the forged that finished it.
async fn check_cut_off(secs: u64) -> (WorkflowRunInfo, String, Forged) {
    let home = tempfile::tempdir().expect("a home");
    let factory = factory_and_program();
    let text = format!(
        "[workflow]\nid = \"checked\"\nversion = 1\nworkspace = \"branch\"\n\n\
         [[step]]\nkey = \"build\"\nkind = \"bot\"\nbot = \"developer\"\n\n\
         [[step]]\nkey = \"test\"\nkind = \"check\"\nrun = \"tests\"\n\
         commands = {}\nneeds = [\"build\"]\n",
        waits(secs)
    );
    forge_testkit::write(factory.path(), "workflows/checked.toml", &text);
    let build = FakeTurn::call(
        "",
        "run_command",
        &serde_json::json!({ "command": "./add.sh b0" }),
    );
    let turns = [build, FakeTurn::text("Built."), FakeTurn::text("Done.")];
    let (_fake, socket) = scripted_model(home.path(), turns.to_vec());
    let vars = [("FORGE_FAKE_MODEL", socket.as_str())];
    let mut forged = Forged::start_with(home.path(), &vars).await;
    let you = forged.client().await;
    let project = register_and_link(&you, factory.path()).await;
    the_project(project.path());
    let start = WorkflowStartParams {
        factory: None,
        workflow: "checked".into(),
        project: Some("app".into()),
        commit: None,
        channel: None,
        card: None,
    };
    let started: WorkflowRunInfo = you
        .call(method::WORKFLOW_START, start)
        .await
        .expect("it starts");
    let branch = started.branch.as_deref().expect("its branch");
    let worktree = worktree(project.path(), branch).await;
    let pid = timeout(WAIT, async {
        loop {
            let pid = std::fs::read_to_string(worktree.join("ignored/pid")).unwrap_or_default();
            if !pid.trim().is_empty() {
                return pid.trim().to_string();
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("the check's child starts");
    drop(you);
    forged.kill();
    std::fs::write(worktree.join("ignored/go"), "").expect("go");
    forged = Forged::start_with(home.path(), &vars).await;
    let you = forged.client().await;
    let done = timeout(WAIT, async {
        loop {
            let run = workflow(&you, started.number).await;
            if run.status != WorkflowStatus::Running {
                return run;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("the workflow ends");
    (done, pid, forged)
}

/// Whether process `pid` is gone, within a few seconds.
async fn gone(pid: &str) -> bool {
    for _ in 0..50 {
        let alive = std::process::Command::new("kill")
            .args(["-0", pid])
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        if !alive {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    false
}

/// A check a kill cut off runs again when forged starts, as the same
/// attempt (spec §9.2): it has no run, and nothing of it was journaled.
#[tokio::test(flavor = "multi_thread")]
async fn a_check_a_kill_cut_off_runs_again_as_the_same_attempt() {
    let (done, pid, _forged) = check_cut_off(2).await;
    let passed = AttemptStatus::Passed;
    let tried: Vec<_> = done
        .attempts
        .iter()
        .map(|a| (a.step.as_str(), a.attempt, a.status))
        .collect();
    assert_eq!(
        tried,
        [("build", 1, passed), ("test", 1, passed)],
        "{done:#?}"
    );
    assert_eq!(done.status, WorkflowStatus::Completed);
    let _ = std::process::Command::new("kill")
        .args(["-9", &pid])
        .status();
}

/// Spec §14.1: forged reaps, when it starts, the process groups of the
/// commands a forged that died had started. Not built: the first run's
/// child is still there when the check runs again (`PROGRESS.md`,
/// follow-ups).
#[tokio::test(flavor = "multi_thread")]
#[ignore = "reaping stale process groups at startup (spec §14.1) isn't built"]
async fn a_killed_forgeds_check_command_is_stopped_when_forged_starts() {
    let (_done, pid, _forged) = check_cut_off(30).await;
    let stopped = gone(&pid).await;
    let _ = std::process::Command::new("kill")
        .args(["-9", &pid])
        .status();
    assert!(
        stopped,
        "the first check's child {pid} outlived the forged that started it"
    );
}
