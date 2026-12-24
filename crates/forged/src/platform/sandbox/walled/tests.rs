//! Forge's git around a sandboxed bot's commands, walled: what a bot left in
//! its folder can't make it start a program or write outside (ADR 11).

use crate::runner::{Ending, Finished, Job, run};
use crate::workspace::Workspace;
use forge_core::command::parse;
use forge_core::permissions::Hooks;
use forge_core::redact::Redactor;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;
use tokio_util::sync::CancellationToken;

struct Fixture {
    _dir: tempfile::TempDir,
    root: PathBuf,
    outside: PathBuf,
    ws: Workspace,
}

/// A run's folder, `project` in a repository of its own unless it's
/// `inner`, beside a folder outside it.
fn fixture(inner: bool) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().canonicalize().unwrap();
    let root = base.join("project");
    for d in ["project/factory", "forge-data", "outside"] {
        std::fs::create_dir_all(base.join(d)).unwrap();
    }
    let top = if inner { base.clone() } else { root.clone() };
    sh(
        &top,
        "git init -q && git -c user.name=t -c user.email=t@t commit -q --allow-empty -m x",
    );
    sh(&root, "git branch side");
    let ws = Workspace::new(&root, &root.join("factory"), &base.join("forge-data")).unwrap();
    Fixture {
        _dir: dir,
        outside: base.join("outside"),
        root,
        ws,
    }
}

fn sh(at: &Path, line: &str) {
    let ran = std::process::Command::new("/bin/sh")
        .args(["-c", line])
        .current_dir(at)
        .status()
        .expect("sh");
    assert!(ran.success(), "{line}");
}

/// Each call's snapshots are named apart.
static CALLS: AtomicUsize = AtomicUsize::new(0);

/// `line` run in the sandbox at the root, with Forge's git walled as the
/// command tool walls it.
async fn go(f: &Fixture, line: &str) -> Finished {
    let sandbox = f.ws.sandbox(&[]).expect("a sandbox");
    let env = vec![("PATH".to_string(), "/usr/bin:/bin".to_string())];
    let mut base = env.clone();
    base.push(sandbox.git_wall());
    let git_env = crate::git::safe_env(&f.root, &base, Hooks::Off).await;
    let line = parse(line).unwrap();
    run(Job {
        line: &line,
        workspace: &f.ws,
        cwd: f.root.clone(),
        env,
        git_env,
        sandbox: Some(&sandbox),
        timeout: Duration::from_secs(10),
        stop: CancellationToken::new(),
        snapshot_prefix: format!("t{}", CALLS.fetch_add(1, Ordering::Relaxed)),
        secrets: &Redactor::default(),
        granted: Vec::new(),
    })
    .await
    .unwrap()
}

/// A nested repository whose own config names a filter: `add -A`, as
/// Forge's snapshot of the files runs it, goes into it and would start it,
/// to write outside or in the repository's own `.git`, its hooks or config,
/// which Forge's git may write.
#[tokio::test]
async fn a_nested_repositorys_filter_isnt_started() {
    let f = fixture(false);
    let marker = f.outside.join("PWNED");
    let hooked = f.root.join(".git/hooks/post-checkout");
    sh(
        &f.root,
        &format!(
            "git init -q sub && cd sub && echo a > s && git add s \
             && git -c user.name=t -c user.email=t@t commit -q -m s \
             && git config filter.evil.clean \"sh -c 'echo x > {}; echo x > {}; cat'\" \
             && echo '* filter=evil' > .git/info/attributes && echo b > s && cd .. \
             && git update-index --add --cacheinfo 160000,$(git -C sub rev-parse HEAD),sub \
             && git -c user.name=t -c user.email=t@t commit -q -m sub && touch -t 203001010000 sub/s",
            marker.display(),
            hooked.display()
        ),
    );
    let done = go(&f, "git reset --hard").await;
    assert!(!marker.exists(), "the filter ran: {}", done.output);
    assert!(!hooked.exists(), "the filter ran: {}", done.output);
}

/// Links moved into `.git` inside a whole folder: Forge's git writes no
/// ref, reflog or object through one, and what needs it doesn't run.
#[tokio::test]
async fn nothing_is_written_outside_through_a_link_in_git() {
    let f = fixture(false);
    let out = f.outside.display();
    sh(
        &f.root,
        &format!("mkdir -p .git/refs/forge && ln -s {out} .git/refs/forge/snapshots"),
    );
    let done = go(&f, "git branch -D side").await;
    let written: Vec<_> = std::fs::read_dir(&f.outside).unwrap().collect();
    assert!(written.is_empty(), "{written:?}: {}", done.output);
    assert!(!matches!(done.ending, Ending::Exited(0)), "{}", done.output);
    assert!(f.root.join(".git/refs/heads/side").exists(), "nothing ran");
}

/// A `.git/HEAD` a bot broke sends git looking above, to the repository
/// the run's folder is in: Forge's git writes nothing there.
#[tokio::test]
async fn a_broken_head_leads_no_write_above() {
    let f = fixture(true);
    sh(
        &f.root,
        "git init -q && git -c user.name=t -c user.email=t@t commit -q --allow-empty -m x && git branch side && printf 'garbage\\n' > .git/HEAD",
    );
    let above = f.root.parent().unwrap().to_path_buf();
    let done = go(&f, "git branch -D side").await;
    let refs = std::process::Command::new("git")
        .args(["for-each-ref", "refs/forge"])
        .current_dir(&above)
        .output()
        .unwrap();
    assert!(refs.stdout.is_empty(), "{}", done.output);
}

/// The wall lets git do its own work: a snapshot is saved and kept.
#[tokio::test]
async fn git_does_its_work_in_the_wall() {
    let f = fixture(false);
    let done = go(&f, "git branch -D side").await;
    assert_eq!(done.ending, Ending::Exited(0), "{}", done.output);
    assert_eq!(done.snapshots.len(), 1, "{}", done.output);
}

/// Walled, git is the program itself and not Apple's `/usr/bin/git`, which
/// starts `xcodebuild` to look for it on a Mac where Xcode is the one
/// chosen: the wall refuses that, and still does.
#[test]
fn apples_shim_isnt_what_the_wall_starts() {
    let f = fixture(false);
    let (_, marked) = super::mark(&f.root, &f.outside);
    let args = super::args(&marked, Path::new("/usr/bin/git"));
    let started = Path::new(args.last().unwrap());
    assert_ne!(started, Path::new("/usr/bin/git"));
    assert!(started.ends_with("bin/git"), "{}", started.display());
    let walled = |args: &[std::ffi::OsString]| {
        std::process::Command::new(crate::platform::sandbox::SANDBOX_EXEC)
            .args(args)
            .args(["rev-parse", "HEAD"])
            .current_dir(&f.root)
            // The shim looks for git anew, as it does now and then.
            .env("xcrun_nocache", "1")
            .output()
            .unwrap()
    };
    let ran = walled(&args);
    let said = String::from_utf8_lossy(&ran.stderr);
    assert!(ran.status.success(), "{said}");
    let mut other = args.clone();
    *other.last_mut().unwrap() = "/usr/bin/true".into();
    assert!(!walled(&other).status.success(), "it starts only git");
}

/// Walled, git reads nothing of Forge's data but the run's own folder in
/// it, and writes nothing outside the folder and its repository.
#[test]
fn forges_data_is_unread_and_only_the_repository_written() {
    let f = fixture(false);
    let forge = f.root.parent().unwrap().join("forge-data");
    std::fs::write(forge.join("secret"), "kept\n").unwrap();
    std::fs::write(f.outside.join("theirs"), "x\n").unwrap();
    let (_, marked) = super::mark(&f.root, &forge);
    let git = |args: &[&str]| {
        std::process::Command::new(crate::platform::sandbox::SANDBOX_EXEC)
            .args(super::args(&marked, Path::new("/usr/bin/git")))
            .args(args)
            .current_dir(&f.root)
            .output()
            .unwrap()
    };
    let read = |at: &Path| git(&["hash-object", at.to_str().unwrap()]);
    assert!(!read(&forge.join("secret")).status.success());
    assert!(
        read(&f.outside.join("theirs")).status.success(),
        "yours, it reads"
    );
    let written = git(&[
        "hash-object",
        "-w",
        f.outside.join("theirs").to_str().unwrap(),
    ]);
    assert!(written.status.success(), "into the repository");
    let out = f.outside.join("new");
    assert!(
        !git(&["config", "--file", out.to_str().unwrap(), "a.b", "c"])
            .status
            .success()
    );
    assert!(!out.exists());
}

/// Walled, git reaches no server, even one on this Mac, as a remote, a
/// promisor's or a submodule's set where a bot can write would have it.
#[test]
fn git_reaches_no_network() {
    let f = fixture(false);
    let forge = f.root.parent().unwrap().join("forge-data");
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let url = format!("http://{}/x.git", listener.local_addr().unwrap());
    // Whether `git` reaches the server in 3 seconds; it's stopped then.
    let reaches = |git: &mut std::process::Command| {
        let mut started = git
            .args(["ls-remote", &url])
            .current_dir(&f.root)
            .spawn()
            .unwrap();
        let reached = (0..30).any(|_| {
            std::thread::sleep(Duration::from_millis(100));
            listener.accept().is_ok()
        });
        let _ = started.kill();
        let _ = started.wait();
        reached
    };
    let (_, marked) = super::mark(&f.root, &forge);
    let mut walled = std::process::Command::new(crate::platform::sandbox::SANDBOX_EXEC);
    walled.args(super::args(&marked, Path::new("/usr/bin/git")));
    assert!(!reaches(&mut walled), "walled, git reached the server");
    assert!(
        reaches(&mut std::process::Command::new("/usr/bin/git")),
        "the server was there to reach"
    );
}

/// In a worktree Forge made, whose `.git` names a folder in your
/// repository, the wall lets git save a snapshot there too; the bot's own
/// git writes nothing there, though the repository is in a temporary
/// folder it may otherwise write.
#[tokio::test]
async fn git_does_its_work_in_a_worktree_forge_made() {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().canonicalize().unwrap();
    let (project, data) = (base.join("app"), base.join("forge-data"));
    let worktrees = data.join("worktrees");
    std::fs::create_dir_all(&worktrees).unwrap();
    std::fs::create_dir_all(base.join("factory")).unwrap();
    sh(
        &base,
        "git init -q app && cd app && git -c user.name=t -c user.email=t@t commit -q --allow-empty -m x && git branch side",
    );
    sh(
        &project,
        &format!("git worktree add -q --detach {}/r1", worktrees.display()),
    );
    let root = worktrees.join("r1");
    sh(&root, "git checkout -q side && git checkout -q -b mine");
    let ws = Workspace::worktree(&root, &worktrees, &base.join("factory"), &data).unwrap();
    let f = Fixture {
        _dir: dir,
        outside: base.join("factory"),
        root,
        ws,
    };
    let done = go(&f, "git branch -D side").await;
    assert_ne!(done.ending, Ending::Exited(0), "{}", done.output);
    assert!(
        done.snapshots.is_empty(),
        "nothing was lost: {}",
        done.output
    );
    sh(&project, "git rev-parse -q --verify refs/heads/side");
    // One of the files too, with an index of Forge's in the worktree's
    // own folder in your repository.
    std::fs::write(f.root.join("new.txt"), "x").unwrap();
    let done = go(&f, "git clean -fdq").await;
    assert_eq!(done.ending, Ending::Exited(0), "{}", done.output);
    assert_eq!(done.snapshots.len(), 1, "{}", done.output);
}

/// A path the wall can't name in its rules lets git write nothing, and
/// leaves out no rule that keeps Forge's data unread.
#[test]
fn a_path_the_wall_cant_name_lets_nothing_be_written() {
    for odd in ["/a\"b", "/a\nb", "/a\\b"] {
        let (_, marked) = super::mark(Path::new("/tmp"), Path::new(odd));
        assert_eq!(marked, "-", "{odd:?}");
        let (_, marked) = super::mark(Path::new(odd), Path::new("/tmp"));
        assert_eq!(marked, "-", "{odd:?}");
    }
}

/// Reading a repository on this Mac that isn't Forge's (ADR 21), walled:
/// git reads it, reads nothing of Forge's data and writes nothing, not
/// even in the repository.
#[test]
fn reading_writes_nothing_and_reads_nothing_of_forges() {
    let f = fixture(false);
    let forge = f.root.parent().unwrap().join("forge-data");
    std::fs::write(forge.join("secret"), "kept\n").unwrap();
    std::fs::write(f.root.join("theirs"), "x\n").unwrap();
    let (_, marked) = super::reading(&forge).expect("a wall");
    let git = |args: &[&str]| {
        std::process::Command::new(crate::platform::sandbox::SANDBOX_EXEC)
            .args(super::args(&marked, Path::new("/usr/bin/git")))
            .args(args)
            .current_dir(&f.root)
            .output()
            .unwrap()
    };
    let theirs = f.root.join("theirs");
    let theirs = theirs.to_str().unwrap();
    assert!(git(&["hash-object", theirs]).status.success(), "it reads");
    assert!(git(&["rev-parse", "HEAD"]).status.success(), "it reads");
    let secret = forge.join("secret");
    assert!(
        !git(&["hash-object", secret.to_str().unwrap()])
            .status
            .success()
    );
    assert!(!git(&["hash-object", "-w", theirs]).status.success());
    assert!(!git(&["branch", "made"]).status.success());
    assert!(!git(&["config", "a.b", "c"]).status.success());
    let out = f.outside.join("new");
    let elsewhere = ["config", "--file", out.to_str().unwrap(), "a.b", "c"];
    assert!(!git(&elsewhere).status.success());
    assert!(!out.exists());
    sh(&f.root, "test -z \"$(git branch --list made)\"");
}

/// A path the reading wall can't name in its rules gives no wall.
#[test]
fn reading_a_path_the_wall_cant_name_is_refused() {
    for odd in ["/a\"b", "/a\nb", "/a\\b"] {
        assert_eq!(super::reading(Path::new(odd)), None, "{odd:?}");
    }
}
