use super::*;
use forge_core::command::parse;
use nix::sys::signal::Signal;

mod git_files;
mod redirects;

struct Fixture {
    _dir: tempfile::TempDir,
    root: PathBuf,
    ws: Workspace,
}

fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().canonicalize().unwrap();
    let root = base.join("project");
    for d in ["project/.git", "project/factory", "forge-data", "outside"] {
        std::fs::create_dir_all(base.join(d)).unwrap();
    }
    std::fs::write(root.join("in.txt"), "b\na\nc\n").unwrap();
    let ws = Workspace::new(&root, &root.join("factory"), &base.join("forge-data")).unwrap();
    Fixture {
        _dir: dir,
        root,
        ws,
    }
}

fn env() -> Vec<(String, String)> {
    vec![("PATH".into(), "/usr/bin:/bin".into())]
}

async fn run_in(f: &Fixture, line: &str, limit: Duration) -> Finished {
    let line = parse(line).unwrap();
    run(Job {
        line: &line,
        workspace: &f.ws,
        cwd: f.root.clone(),
        env: env(),
        git_env: env(),
        sandbox: None,
        timeout: limit,
        stop: CancellationToken::new(),
        snapshot_prefix: "t".into(),
        secrets: &Redactor::default(),
        granted: Vec::new(),
    })
    .await
    .unwrap()
}

async fn sh(f: &Fixture, line: &str) -> Finished {
    run_in(f, line, Duration::from_secs(20)).await
}

#[tokio::test]
async fn a_secret_reaches_only_the_command_its_given_to() {
    let f = fixture();
    let given = |line: &str, to: usize| {
        let line = parse(line).unwrap();
        let mut granted = vec![Vec::new(); line.segments.len()];
        granted[to] = vec![("STRIPE_TEST_KEY".to_string(), "sk_test_9".to_string())];
        let ws = &f.ws;
        let cwd = f.root.clone();
        async move {
            run(Job {
                line: &line,
                workspace: ws,
                cwd,
                env: env(),
                git_env: env(),
                sandbox: None,
                timeout: Duration::from_secs(20),
                stop: CancellationToken::new(),
                snapshot_prefix: "t".into(),
                secrets: &Redactor::default(),
                granted,
            })
            .await
            .unwrap()
            .output
        }
    };
    let seen = |out: &str| out.matches("STRIPE_TEST_KEY=sk_test_9").count();
    assert_eq!(seen(&given("env ; env", 0).await), 1);
    assert_eq!(seen(&given("true && env", 0).await), 0);
    assert_eq!(seen(&given("true && env", 1).await), 1);
    // Down a pipe, the next command gets the output, not the variable.
    assert_eq!(seen(&given("env | grep STRIPE", 0).await), 1);
    assert_eq!(seen(&given("env | grep STRIPE ; env", 1).await), 0);
    // A pipeline that doesn't run still has its place in the line.
    assert_eq!(seen(&given("false && env ; env", 2).await), 1);
    assert_eq!(seen(&given("false && env ; env", 1).await), 0);
    assert_eq!(seen(&sh(&f, "env").await.output), 0);
}

#[tokio::test]
async fn runs_argv_directly_with_only_the_given_environment() {
    let f = fixture();
    let done = sh(&f, "env").await;
    assert_eq!(done.ending, Ending::Exited(0));
    let mut lines: Vec<&str> = done.output.lines().collect();
    lines.sort_unstable();
    assert_eq!(lines, ["CI=1", "PATH=/usr/bin:/bin"]);

    // No shell: `$HOME` and `*` would be refused by the parser, and
    // quoting reaches the program as one word.
    let done = sh(&f, "printf '%s|' 'a b' c").await;
    assert_eq!(done.output, "a b|c|");
    assert_eq!(
        sh(&f, "pwd").await.output.trim(),
        f.root.display().to_string()
    );
}

#[tokio::test]
async fn stdin_is_closed_and_exit_codes_come_back() {
    let f = fixture();
    let done = sh(&f, "cat").await;
    assert_eq!((done.ending, done.output.as_str()), (Ending::Exited(0), ""));
    assert_eq!(sh(&f, "false").await.ending, Ending::Exited(1));
    let missing = sh(&f, "no-such-program-xyz").await;
    assert_eq!(missing.ending, Ending::Exited(127));
    assert!(
        missing
            .output
            .contains("command not found: no-such-program-xyz")
    );
}

#[tokio::test]
async fn operators_follow_the_shells_rules() {
    let f = fixture();
    assert_eq!(sh(&f, "true && echo yes").await.output, "yes\n");
    assert_eq!(sh(&f, "false && echo yes").await.output, "");
    assert_eq!(sh(&f, "false || echo fallback").await.output, "fallback\n");
    assert_eq!(sh(&f, "false && echo no || echo yes").await.output, "yes\n");
    let both = sh(&f, "false ; echo after").await;
    assert_eq!(
        (both.ending, both.output.as_str()),
        (Ending::Exited(0), "after\n")
    );
    assert_eq!(sh(&f, "echo x | false").await.ending, Ending::Exited(1));
}

#[tokio::test]
async fn pipes_and_redirects_inside_the_workspace() {
    let f = fixture();
    assert_eq!(sh(&f, "sort < in.txt | head -n 2").await.output, "a\nb\n");
    sh(&f, "echo one > out/log.txt").await;
    sh(&f, "echo two >> out/log.txt").await;
    assert_eq!(
        std::fs::read_to_string(f.root.join("out/log.txt")).unwrap(),
        "one\ntwo\n"
    );
    let done = sh(&f, "ls no-such-file 2>&1 > err.txt").await;
    assert!(
        done.output.contains("no-such-file"),
        "stderr went to the old stdout"
    );
    let done = sh(&f, "ls no-such-file > both.txt 2>&1").await;
    assert_eq!(done.output, "");
    assert!(
        std::fs::read_to_string(f.root.join("both.txt"))
            .unwrap()
            .contains("no-such-file")
    );
}

/// A line a secret now runs across isn't run: it was checked before the
/// secret was found.
#[tokio::test]
async fn a_line_a_secret_runs_across_is_never_run() {
    let f = fixture();
    let parsed = parse("touch made.txt ; touch abc;def12345").unwrap();
    let secrets = Redactor::new(["abc;def12345".to_string()]);
    let refused = run(Job {
        line: &parsed,
        workspace: &f.ws,
        cwd: f.root.clone(),
        env: env(),
        git_env: env(),
        sandbox: None,
        timeout: Duration::from_secs(5),
        stop: CancellationToken::new(),
        snapshot_prefix: "t".into(),
        secrets: &secrets,
        granted: Vec::new(),
    })
    .await;
    assert!(matches!(refused, Err(RunError::Crosses)), "{refused:?}");
    assert!(!f.root.join("made.txt").exists(), "it ran");
}

/// Nor one a value hides the program of, which is always shown: the value
/// was found since the line was checked.
#[tokio::test]
async fn a_line_whose_program_a_secret_hides_is_never_run() {
    let f = fixture();
    let parsed = parse("env A=1 touch made.txt").unwrap();
    let secrets = Redactor::default().and_found(["env A=1 touch made.txt".to_string()]);
    let refused = run(Job {
        line: &parsed,
        workspace: &f.ws,
        cwd: f.root.clone(),
        env: env(),
        git_env: env(),
        sandbox: None,
        timeout: Duration::from_secs(5),
        stop: CancellationToken::new(),
        snapshot_prefix: "t".into(),
        secrets: &secrets,
        granted: Vec::new(),
    })
    .await;
    assert!(matches!(refused, Err(RunError::Crosses)), "{refused:?}");
    assert!(!f.root.join("made.txt").exists(), "it ran");
}

#[tokio::test]
async fn redirects_outside_the_workspace_are_refused_before_anything_runs() {
    let f = fixture();
    let outside = f.root.parent().unwrap().join("outside");
    for line in [
        "echo x > .git/config",
        "echo x > .GIT/hooks/pre-commit",
        "echo x > factory/forge.toml",
        "echo x > ../outside/x",
        "touch made.txt ; echo x > /tmp/forge-outside.txt",
        "cat < ../outside/secret",
    ] {
        let parsed = parse(line).unwrap();
        let refused = run(Job {
            line: &parsed,
            workspace: &f.ws,
            cwd: f.root.clone(),
            env: env(),
            git_env: env(),
            sandbox: None,
            timeout: Duration::from_secs(5),
            stop: CancellationToken::new(),
            snapshot_prefix: "t".into(),
            secrets: &Redactor::default(),
            granted: Vec::new(),
        })
        .await;
        assert!(matches!(refused, Err(RunError::Path(_))), "{line}");
    }
    assert!(!f.root.join("made.txt").exists(), "nothing ran");
    assert!(!f.root.join(".git/config").exists());
    assert!(!f.root.join("factory/forge.toml").exists());
    assert!(!outside.join("x").exists());
}

#[tokio::test]
async fn a_command_that_runs_too_long_is_stopped_with_its_children() {
    let f = fixture();
    let started = std::time::Instant::now();
    // `sh` here is a program a bot was allowed to run, not Forge's shell.
    let done = run_in(
        &f,
        "sh -c 'sleep 30 & sleep 30'",
        Duration::from_millis(300),
    )
    .await;
    assert_eq!(done.ending, Ending::TimedOut(Duration::from_millis(300)));
    assert!(started.elapsed() < Duration::from_secs(10));
}

#[tokio::test]
async fn what_a_stopped_command_left_running_is_stopped_too() {
    let pid = left_running("sh -c 'sleep 30 & echo $! > bg.pid; wait'").await;
    assert!(gone(pid).await, "the background sleep is gone");
}

/// The command itself ends at SIGTERM and nothing holds its output, so
/// nothing else tells that a process it started goes on.
#[tokio::test]
async fn what_a_stopped_command_left_running_is_killed_if_it_ignores_sigterm() {
    // Its number is told once it ignores the signal.
    let line = "sh -c '(trap \"\" TERM; : > deaf; while :; do sleep 1; done) > /dev/null 2>&1 & \
                while [ ! -e deaf ]; do sleep 0.01; done; echo $! > bg.pid; wait'";
    let pid = left_running(line).await;
    assert!(gone(pid).await, "it was killed");
}

/// A command that waits for a process it started, which first does `alone`
/// and then writes its number.
fn starts_one_that(alone: &str) -> String {
    format!(
        "perl -e 'use POSIX; if (!fork) {{ {alone}; open(my $p, \">\", \"bg.pid\"); \
         print $p \"$$\\n\"; close($p); exec(\"sleep\", \"60\") }} wait'"
    )
}

/// As `swift test` does with its helper: the signal to the command's group
/// doesn't reach it, and its parent ends at once.
#[tokio::test]
async fn whats_in_a_group_of_its_own_is_stopped_too() {
    let pid = left_running(&starts_one_that("setpgrp(0, 0)")).await;
    assert!(gone(pid).await);
}

#[tokio::test]
async fn whats_in_a_session_of_its_own_is_stopped_too() {
    let pid = left_running(&starts_one_that("setsid()")).await;
    assert!(gone(pid).await);
}

#[tokio::test]
async fn whats_in_a_session_of_its_own_and_ignores_sigterm_is_killed() {
    let deaf = "setsid(); $SIG{TERM} = \"IGNORE\"";
    let pid = left_running(&starts_one_that(deaf)).await;
    assert!(gone(pid).await);
}

/// A process whose parent ended before the command was stopped is found by
/// the command's group, if it stayed in it.
#[tokio::test]
async fn an_orphan_in_the_commands_group_is_stopped_too() {
    let line = "sh -c 'sh -c \"sleep 60 & echo \\$! > bg.pid\"; sleep 60'";
    let pid = left_running(line).await;
    assert!(gone(pid).await);
}

/// One whose parent ended only after a while was seen before that.
#[tokio::test]
async fn an_orphan_that_was_seen_with_its_parent_is_stopped_too() {
    let line = "perl -e 'use POSIX; if (!fork) { if (fork) { sleep 2; exit 0 } setsid(); \
                select(undef, undef, undef, 0.05) while getppid() != 1; \
                open(my $p, \">\", \"bg.pid\"); print $p \"$$\\n\"; close($p); \
                exec(\"sleep\", \"60\") } sleep 60'";
    let pid = left_running(line).await;
    assert!(gone(pid).await);
}

/// The limit of what can be found: if its parent ended before any look saw
/// it, nothing says whose a process in a session of its own was. It's left
/// alone, as a stranger's is.
#[tokio::test]
async fn an_orphan_in_a_session_of_its_own_isnt_found() {
    let line = "perl -e 'use POSIX; if (!fork) { exit 0 if fork; setsid(); \
                select(undef, undef, undef, 0.05) while getppid() != 1; \
                open(my $p, \">\", \"bg.pid\"); print $p \"$$\\n\"; close($p); \
                open(STDOUT, \">\", \"/dev/null\"); open(STDERR, \">\", \"/dev/null\"); \
                exec(\"sleep\", \"60\") } sleep 60'";
    let pid = left_running(line).await;
    let pid = nix::unistd::Pid::from_raw(pid);
    let ended = nix::sys::signal::kill(pid, Signal::SIGKILL);
    assert_eq!(ended, Ok(()), "it still ran");
}

#[tokio::test]
async fn a_process_the_command_didnt_start_lives_on() {
    let mut cmd = Command::new("sleep");
    cmd.arg("60").process_group(0).kill_on_drop(true);
    let mut stranger = process::spawn(&mut cmd).unwrap();
    let pid = left_running(&starts_one_that("setsid()")).await;
    assert!(gone(pid).await);
    assert_eq!(stranger.try_wait().unwrap(), None, "it still runs");
}

#[test]
fn what_couldnt_be_ended_is_told_with_its_number_and_name() {
    assert_eq!(told(&Left::Running(Vec::new())), None);
    let one = |pid, name: Option<&str>| Survivor {
        pid,
        name: name.map(String::from),
    };
    let left = Left::Running(vec![one(41, Some("helper")), one(42, None)]);
    assert_eq!(
        told(&left).unwrap(),
        "forge: the command was stopped, but this couldn't be ended and still runs: \
         41 (helper), 42\n"
    );
    let unknown = |found| {
        let why = std::io::Error::other("`ps` failed");
        told(&Left::Unknown { why, found }).unwrap()
    };
    let none = unknown(Vec::new());
    assert!(
        none.ends_with("(`ps` failed), so something may still run\n"),
        "{none}"
    );
    let some = unknown(vec![one(41, Some("helper")), one(42, None)]);
    assert!(
        some.ends_with("(`ps` failed), so something may still run, such as 41 (helper), 42\n"),
        "{some}"
    );
}

/// The output is held by something Forge couldn't find, and by then the
/// number of a command that ended leads another program's group.
#[tokio::test]
async fn a_group_whose_number_was_given_out_again_isnt_killed_for_the_output() {
    let mut cmd = Command::new("sleep");
    cmd.arg("60").process_group(0).kill_on_drop(true);
    let mut stranger = process::spawn(&mut cmd).unwrap();
    let held = tokio::spawn(std::future::pending::<()>());
    drain(held, &[stranger.id().unwrap()]).await;
    assert_eq!(stranger.try_wait().unwrap(), None, "it still runs");
}

/// Have `line`, which never ends, stopped at its time limit; the pid it had
/// written to `bg.pid` by then, of a process it started.
///
/// The limit also counts the time the command takes to start, which is long
/// on a busy Mac: one that got nowhere is given more.
async fn left_running(line: &str) -> i32 {
    for limit in [500, 4_000, 16_000].map(Duration::from_millis) {
        let f = fixture();
        let done = run_in(&f, line, limit).await;
        assert_eq!(done.ending, Ending::TimedOut(limit));
        // Made before the number is in it.
        let pid = std::fs::read_to_string(f.root.join("bg.pid")).unwrap_or_default();
        if let Some(pid) = pid.strip_suffix('\n') {
            return pid.parse().unwrap();
        }
    }
    panic!("the command never got to start anything");
}

/// Whether process `pid` is gone, or is once it's reaped, which isn't
/// forged's to do for a process that isn't its child. Killed if it isn't.
async fn gone(pid: i32) -> bool {
    let pid = nix::unistd::Pid::from_raw(pid);
    for _ in 0..40 {
        if nix::sys::signal::kill(pid, None) == Err(nix::errno::Errno::ESRCH) {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    if pid.as_raw() > 1 {
        let _ = nix::sys::signal::kill(pid, Signal::SIGKILL);
    }
    false
}

#[tokio::test]
async fn output_held_open_by_an_escaped_process_is_closed_under_it() {
    let f = fixture();
    // A process in a session of its own, out of reach of the group
    // signals, writing to the output until a write fails.
    let escape = "perl -e 'exit 0 if fork; use POSIX; setsid(); \
                  open(my $p, \">\", \"escaped.pid\"); print $p $$; close($p); \
                  while (1) { syswrite(STDOUT, \"x\") or exit 0; select(undef,undef,undef,0.05) }'";
    let started = std::time::Instant::now();
    let done = run_in(&f, escape, Duration::from_secs(30)).await;
    assert_eq!(done.ending, Ending::Exited(0));
    assert!(
        started.elapsed() < DRAIN_GRACE * 3,
        "{:?}",
        started.elapsed()
    );
    let pid = std::fs::read_to_string(f.root.join("escaped.pid")).unwrap();
    let gone = gone(pid.trim().parse().unwrap()).await;
    assert!(gone, "its writes fail once the output is closed");
}

#[test]
fn forges_own_lines_wait_for_room_without_blocking_the_reader() {
    // On a runtime with one thread, as forged's tests run it: a write
    // that blocked it would stop the task that empties the pipe.
    let (done, finished) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let f = fixture();
        // `yes` keeps the output full while Forge writes a line of its
        // own: the snapshot can't be saved here (no repo), so it says so.
        let line = "sh -c 'yes &' ; git reset --hard";
        let _ = done.send(rt.block_on(run_in(&f, line, Duration::from_secs(3))).ending);
    });
    let ending = finished
        .recv_timeout(Duration::from_secs(30))
        .expect("the run ends");
    assert_eq!(ending, Ending::Exited(1), "`git reset --hard` didn't run");
}

#[tokio::test]
async fn a_command_that_ignores_sigterm_gets_sigkill() {
    let f = fixture();
    let started = std::time::Instant::now();
    let done = run_in(
        &f,
        "sh -c 'trap \"\" TERM; sleep 30'",
        Duration::from_millis(200),
    )
    .await;
    assert_eq!(done.ending, Ending::TimedOut(Duration::from_millis(200)));
    let took = started.elapsed();
    assert!(took >= KILL_GRACE, "it got the grace period: {took:?}");
    assert!(took < KILL_GRACE * 3, "{took:?}");
}

#[tokio::test]
async fn a_stopped_run_stops_its_command() {
    let f = fixture();
    let line = parse("sleep 30").unwrap();
    let stop = CancellationToken::new();
    let stopper = stop.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(100)).await;
        stopper.cancel();
    });
    let done = run(Job {
        line: &line,
        workspace: &f.ws,
        cwd: f.root.clone(),
        env: env(),
        git_env: env(),
        sandbox: None,
        timeout: Duration::from_secs(60),
        stop,
        snapshot_prefix: "t".into(),
        secrets: &Redactor::default(),
        granted: Vec::new(),
    })
    .await
    .unwrap();
    assert_eq!(done.ending, Ending::Stopped);
}

#[test]
fn output_keeps_its_start_and_end() {
    let mut c = Captured::default();
    c.push(&vec![b'a'; KEEP_HEAD]);
    c.push(&vec![b'b'; KEEP_TAIL + 10]);
    c.push(b"end");
    let text = c.text();
    assert!(text.starts_with('a') && text.ends_with("bend"));
    assert!(text.contains("[… 13 bytes of output not kept …]"));
    assert!(text.len() < KEEP_HEAD + KEEP_TAIL + 100);
}

/// What a sandboxed command moved into its folder whole, past the
/// sandbox's names, is taken out before Forge's git or the next command
/// runs, and the line stops there.
#[tokio::test]
async fn a_repository_moved_in_whole_is_taken_out() {
    let f = fixture();
    let sandbox = f.ws.sandbox(&[]).expect("a sandbox");
    let line = parse(
        "sh -c 'mkdir -p \"$TMPDIR/r/.git\" && echo x > \"$TMPDIR/r/.git/config\" && \
         mv \"$TMPDIR/r\" nest' ; echo after",
    )
    .unwrap();
    let done = run(Job {
        line: &line,
        workspace: &f.ws,
        cwd: f.root.clone(),
        env: env(),
        git_env: env(),
        sandbox: Some(&sandbox),
        timeout: Duration::from_secs(10),
        stop: CancellationToken::new(),
        snapshot_prefix: "t".into(),
        secrets: &Redactor::default(),
        granted: Vec::new(),
    })
    .await
    .unwrap();
    assert!(done.output.contains("moved `nest/.git`"), "{}", done.output);
    assert!(!done.output.contains("after"), "{}", done.output);
    assert_eq!(done.ending, Ending::Exited(1));
    assert!(f.root.join("nest").exists() && !f.root.join("nest/.git").exists());
}

/// What's planted between a run's commands, by a process that outlived
/// its own, is taken out by the next: what was there is what was there
/// before the run's first command.
#[tokio::test]
async fn whats_planted_between_commands_is_taken_out_by_the_next() {
    let f = fixture();
    let sandbox = f.ws.sandbox(&[]).expect("a sandbox");
    let plants = sandbox.plants();
    let sandbox = sandbox.keeping(plants);
    std::fs::create_dir_all(f.root.join("later/.git")).unwrap();
    // Gone before the line runs, and so before Forge's own git looks.
    let line = parse("test ! -e later/.git && echo clean").unwrap();
    let done = run(Job {
        line: &line,
        workspace: &f.ws,
        cwd: f.root.clone(),
        env: env(),
        git_env: env(),
        sandbox: Some(&sandbox),
        timeout: Duration::from_secs(10),
        stop: CancellationToken::new(),
        snapshot_prefix: "t".into(),
        secrets: &Redactor::default(),
        granted: Vec::new(),
    })
    .await
    .unwrap();
    assert!(
        done.output.contains("moved `later/.git`"),
        "{}",
        done.output
    );
    assert!(done.output.contains("clean"), "{}", done.output);
    assert!(!f.root.join("later/.git").exists());
}

/// What forged can't take out stops the line, and git runs there no more,
/// but the snapshot saved before a git write that ran is kept and told.
#[tokio::test]
async fn a_stuck_plant_keeps_the_snapshot_saved_before() {
    let f = fixture();
    let git = |args: &[&str]| {
        let ran = std::process::Command::new("git")
            .args(args)
            .current_dir(&f.root)
            .output()
            .expect("git");
        assert!(ran.status.success(), "{args:?}");
    };
    std::fs::remove_dir(f.root.join(".git")).unwrap();
    git(&["init", "-q"]);
    git(&[
        "-c",
        "user.name=t",
        "-c",
        "user.email=t@t",
        "commit",
        "-q",
        "--allow-empty",
        "-m",
        "x",
    ]);
    git(&["branch", "side"]);
    let sandbox = f.ws.sandbox(&[]).expect("a sandbox");
    let line = parse(
        "git branch -D side | sh -c 'mkdir -p \"$TMPDIR/n/.git\" && mv \"$TMPDIR/n\" n && \
         chmod 0 n' ; echo after",
    )
    .unwrap();
    let done = run(Job {
        line: &line,
        workspace: &f.ws,
        cwd: f.root.clone(),
        env: env(),
        git_env: env(),
        sandbox: Some(&sandbox),
        timeout: Duration::from_secs(10),
        stop: CancellationToken::new(),
        snapshot_prefix: "t".into(),
        secrets: &Redactor::default(),
        granted: Vec::new(),
    })
    .await
    .unwrap();
    let _ = std::fs::set_permissions(
        f.root.join("n"),
        std::os::unix::fs::PermissionsExt::from_mode(0o755),
    );
    assert!(done.output.contains("couldn't read `n`"), "{}", done.output);
    assert!(!done.output.contains("after"), "{}", done.output);
    assert_eq!(done.ending, Ending::Exited(1));
    // What it left may still move refs: it can't be known (ADR 13).
    assert_eq!(done.moves, git::Moves::Unknown);
    assert_eq!(done.snapshots.len(), 1, "{}", done.output);
    assert!(
        done.output.contains("saved your work as"),
        "{}",
        done.output
    );
}

/// A sandboxed bot runs git only in the run's own repository: in one inside
/// its folder, already there or planted (a test's bare repository), git
/// isn't run, by it or by Forge, whose snapshot would run there.
#[tokio::test]
async fn a_sandboxed_bot_runs_git_only_in_the_runs_own_repository() {
    let f = fixture();
    let sh = |line: &str| {
        let ran = std::process::Command::new("/bin/sh")
            .args(["-c", line])
            .current_dir(&f.root)
            .status()
            .expect("sh");
        assert!(ran.success(), "{line}");
    };
    std::fs::remove_dir(f.root.join(".git")).unwrap();
    sh(
        "git init -q && git -c user.name=t -c user.email=t@t commit -q --allow-empty -m x \
        && git branch side && mkdir -p src fx/objects fx/refs \
        && printf 'ref: refs/heads/main\\n' > fx/HEAD && printf '[core]\\n\\tbare = true\\n' > fx/config",
    );
    let sandbox = f.ws.sandbox(&[]).expect("a sandbox");
    let go = |cwd: &str, line: &str| {
        let line = parse(line).unwrap();
        let cwd = f.root.join(cwd);
        let sandbox = &sandbox;
        let ws = &f.ws;
        async move {
            run(Job {
                line: &line,
                workspace: ws,
                cwd,
                env: env(),
                git_env: env(),
                sandbox: Some(sandbox),
                timeout: Duration::from_secs(10),
                stop: CancellationToken::new(),
                snapshot_prefix: "t".into(),
                secrets: &Redactor::default(),
                granted: Vec::new(),
            })
            .await
            .unwrap()
        }
    };
    let done = go("fx", "git branch -D side").await;
    assert!(
        done.output
            .contains("`fx` is a repository inside the run's folder"),
        "{}",
        done.output
    );
    let done = go("fx/refs", "git log").await;
    assert!(
        done.output.contains("`fx` is a repository"),
        "{}",
        done.output
    );
    let done = go("src", "git branch -D side").await;
    assert_eq!(done.ending, Ending::Exited(0), "{}", done.output);
    assert_eq!(done.snapshots.len(), 1, "{}", done.output);
}

/// The refs a line moved are known whatever its words (ADR 13): a commit a
/// script makes, a branch put on a commit there already, the worktree's
/// `HEAD`. A line that moves none moved none; outside a repository, none.
#[tokio::test]
async fn a_line_moves_what_it_moves_whatever_its_words() {
    let f = fixture();
    assert_eq!(sh(&f, "echo outside").await.moves, git::Moves::default());
    std::fs::remove_dir(f.root.join(".git")).unwrap();
    let who = "GIT_AUTHOR_NAME=t GIT_AUTHOR_EMAIL=t@t GIT_COMMITTER_NAME=t GIT_COMMITTER_EMAIL=t@t";
    let first = sh(
        &f,
        &format!("sh -c 'git init -q -b main && {who} git commit -q --allow-empty -m one'"),
    )
    .await;
    assert_eq!(
        first.moves,
        git::Moves::default(),
        "no repository before it"
    );
    let rev = |name: &str| {
        let out = std::process::Command::new("git")
            .args(["rev-parse", name])
            .current_dir(&f.root)
            .output()
            .expect("git");
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    };
    let one = rev("main");
    let made = sh(
        &f,
        &format!("sh -c '{who} git commit -q --allow-empty -m two'"),
    )
    .await;
    let two = rev("main");
    let moved = |all: &[(&str, &str)]| {
        let all = all.iter().map(|(name, sha)| forge_store::run_moves::Move {
            name: (*name).into(),
            sha: (*sha).into(),
        });
        git::Moves::Known(all.collect())
    };
    assert_eq!(
        made.moves,
        moved(&[("HEAD", &two), ("refs/heads/main", &two)])
    );
    let put = sh(&f, &format!("git branch old {one}")).await;
    assert_eq!(put.moves, moved(&[("refs/heads/old", &one)]));
    assert_eq!(sh(&f, "git status --short").await.moves, moved(&[]));
}

/// A sandboxed line in a worktree Forge made can't move your repository's
/// refs, which are in your checkout's `.git`: what moves while it runs is
/// someone else's, so it lists none (ADR 13).
#[tokio::test]
async fn a_sandboxed_line_in_a_made_worktree_moves_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().canonicalize().unwrap();
    let (project, data) = (base.join("app"), base.join("forge-data"));
    let worktrees = data.join("worktrees");
    std::fs::create_dir_all(&worktrees).unwrap();
    std::fs::create_dir_all(base.join("factory")).unwrap();
    std::fs::create_dir_all(&project).unwrap();
    let git = |at: &Path, args: &[&str]| {
        let ran = std::process::Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args(args)
            .current_dir(at)
            .output()
            .expect("git");
        assert!(ran.status.success(), "{args:?}");
    };
    git(&project, &["init", "-q"]);
    git(&project, &["commit", "-q", "--allow-empty", "-m", "x"]);
    let root = worktrees.join("r1");
    git(
        &project,
        &[
            "worktree",
            "add",
            "-q",
            "--detach",
            &root.display().to_string(),
        ],
    );
    let ws = Workspace::worktree(&root, &worktrees, &base.join("factory"), &data).unwrap();
    let sandbox = ws
        .sandbox(std::slice::from_ref(&project))
        .expect("a sandbox");
    let line = parse("sleep 1").unwrap();
    let yours = {
        let project = project.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            let ran = std::process::Command::new("git")
                .args(["branch", "yours"])
                .current_dir(&project)
                .status()
                .expect("git");
            assert!(ran.success());
        })
    };
    let done = run(Job {
        line: &line,
        workspace: &ws,
        cwd: root.clone(),
        env: env(),
        git_env: env(),
        sandbox: Some(&sandbox),
        timeout: Duration::from_secs(10),
        stop: CancellationToken::new(),
        snapshot_prefix: "t".into(),
        secrets: &Redactor::default(),
        granted: Vec::new(),
    })
    .await
    .unwrap();
    yours.join().unwrap();
    assert_eq!(done.ending, Ending::Exited(0), "{}", done.output);
    assert_eq!(done.moves, git::Moves::default());
}

/// A linked project that is part of a repository, or whose git folder is
/// elsewhere, keeps the whole repository from a sandboxed line, even in a
/// temporary folder it may otherwise write: no ref, hook or file of it is
/// written, from a worktree Forge made of it or anywhere else.
#[tokio::test]
async fn a_sandboxed_line_cant_write_the_repository_of_a_project() {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().canonicalize().unwrap();
    let (repo, data) = (base.join("R"), base.join("forge-data"));
    let worktrees = data.join("worktrees");
    for folder in [
        repo.join("api"),
        repo.join("web"),
        worktrees.clone(),
        base.join("factory"),
    ] {
        std::fs::create_dir_all(folder).unwrap();
    }
    std::fs::write(repo.join("api/a"), "a\n").unwrap();
    let git = |at: &Path, args: &[&str]| {
        let ran = std::process::Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args(args)
            .current_dir(at)
            .output()
            .expect("git");
        assert!(ran.status.success(), "{args:?}");
    };
    git(&repo, &["init", "-q"]);
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-q", "-m", "x"]);
    // A project whose `.git` names its git folder, elsewhere.
    let (apart, apart_git) = (base.join("S"), base.join("S-git"));
    std::fs::create_dir_all(&apart).unwrap();
    let separate = format!("--separate-git-dir={}", apart_git.display());
    git(&apart, &["init", "-q", &separate]);
    let root = worktrees.join("r1");
    git(
        &repo,
        &[
            "worktree",
            "add",
            "-q",
            "--detach",
            &root.display().to_string(),
        ],
    );
    let ws = Workspace::worktree(&root, &worktrees, &base.join("factory"), &data).unwrap();
    let sandbox = ws
        .sandbox(&[repo.join("api"), apart.clone()])
        .expect("a sandbox");
    let refs = || {
        let out = std::process::Command::new("git")
            .args(["for-each-ref"])
            .current_dir(&repo)
            .output()
            .expect("git");
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    let before = refs();
    let hook = repo.join(".git/hooks/post-checkout");
    let elsewhere = apart_git.join("hooks/post-checkout");
    let lines = [
        "git branch x".to_string(),
        format!("touch {}", hook.display()),
        format!("touch {}", repo.join("web/b").display()),
        format!("touch {}", elsewhere.display()),
    ];
    for line in &lines {
        let done = sandboxed(&ws, &sandbox, &root, line).await;
        assert_ne!(done.ending, Ending::Exited(0), "{line}: {}", done.output);
    }
    // With no project linked, the repository the worktree names is kept.
    let alone = ws.sandbox(&[]).expect("a sandbox");
    let done = sandboxed(&ws, &alone, &root, "git branch y").await;
    assert_ne!(done.ending, Ending::Exited(0), "{}", done.output);
    assert_eq!(refs(), before);
    for written in [hook, repo.join("web/b"), elsewhere] {
        assert!(!written.exists(), "{}", written.display());
    }
    let done = sandboxed(&ws, &sandbox, &root, "touch mine").await;
    assert_eq!(
        done.ending,
        Ending::Exited(0),
        "its own folder: {}",
        done.output
    );
}

/// A sandboxed line that works in your checkout (a bot sandboxed always)
/// still commits there: its own repository is what git writes as it works.
#[tokio::test]
async fn a_sandboxed_line_commits_in_the_checkout_it_works_in() {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().canonicalize().unwrap();
    let (project, data) = (base.join("app"), base.join("forge-data"));
    for folder in [&project, &data, &base.join("factory")] {
        std::fs::create_dir_all(folder).unwrap();
    }
    let ran = std::process::Command::new("git")
        .args(["init", "-q"])
        .current_dir(&project)
        .status()
        .expect("git");
    assert!(ran.success());
    let ws = Workspace::new(&project, &base.join("factory"), &data).unwrap();
    let sandbox = ws
        .sandbox(std::slice::from_ref(&project))
        .expect("a sandbox");
    let line = "git -c user.name=t -c user.email=t@t commit -q --allow-empty -m mine";
    let done = sandboxed(&ws, &sandbox, &project, line).await;
    assert_eq!(done.ending, Ending::Exited(0), "{}", done.output);
}

/// Run `line` in `sandbox`, from `cwd` in `ws`.
async fn sandboxed(ws: &Workspace, sandbox: &Sandbox, cwd: &Path, line: &str) -> Finished {
    let line = parse(line).unwrap();
    run(Job {
        line: &line,
        workspace: ws,
        cwd: cwd.to_path_buf(),
        env: env(),
        git_env: env(),
        sandbox: Some(sandbox),
        timeout: Duration::from_secs(10),
        stop: CancellationToken::new(),
        snapshot_prefix: "t".into(),
        secrets: &Redactor::default(),
        granted: Vec::new(),
    })
    .await
    .unwrap()
}
