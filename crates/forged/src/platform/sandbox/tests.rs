//! Real programs in the real sandbox. The system's temporary folders are
//! swapped for one of the test's own: everything here is in a temporary
//! folder, so nothing else could be shown to be refused.

use super::*;
use forge_proto::paths::OPENED_FOLDER;
use std::fs;
use std::os::unix::net::UnixListener;

/// Your home with a project in it, Forge's data with a run's worktree in
/// it, and a temporary folder.
struct Mac {
    _dir: tempfile::TempDir,
    home: PathBuf,
}

/// A program's exit code and what it printed.
struct Ran {
    ok: bool,
    said: String,
}

impl Mac {
    fn new() -> Self {
        let dir = tempfile::tempdir().expect("a folder");
        let home = dir.path().canonicalize().expect("its real path");
        for folder in [
            "project/.git/hooks",
            "project/src",
            "factory",
            "forge/secrets",
            "forge/worktrees/run-1",
            "forge/worktrees/run-2",
            "temp",
        ] {
            fs::create_dir_all(home.join(folder)).expect("a folder");
        }
        for file in [
            "note.txt",
            "project/src/lib.rs",
            "project/.git/config",
            "project/.git/index",
            "factory/forge.toml",
            "forge/local.toml",
            "forge/secrets/KEY",
            "forge/worktrees/run-1/.git",
            "forge/worktrees/run-1/lib.rs",
            "forge/worktrees/run-2/lib.rs",
        ] {
            fs::write(home.join(file), "as it was\n").expect("a file");
        }
        Self { _dir: dir, home }
    }

    /// Run a shell line in the sandbox of a run that works in `work`.
    async fn run(&self, work: &str, line: &str) -> Ran {
        let yours = [self.home.join("project"), self.home.join("factory")];
        let work = self.home.join(work).components().collect::<PathBuf>();
        let folders = Folders {
            work: &work,
            yours: &yours,
            forge: &self.home.join("forge"),
            made: work.starts_with(self.home.join("forge/worktrees")),
        };
        let sandbox = Sandbox::with_temp(&folders, &[self.home.join("temp")]);
        let out = sandbox
            .command("/bin/sh")
            .args(["-c", line])
            .current_dir(&work)
            .env("H", &self.home)
            .output()
            .await
            .expect("sandbox-exec");
        let said = [out.stdout, out.stderr].concat();
        Ran {
            ok: out.status.success(),
            said: String::from_utf8_lossy(&said).into_owned(),
        }
    }

    async fn refuses(&self, work: &str, line: &str) {
        let ran = self.run(work, line).await;
        assert!(!ran.ok, "in {work}, `{line}` ran: {}", ran.said);
        // Not for another reason, such as a word misspelled here.
        let denied = ["not permitted", "can't open", "cannot create"];
        assert!(
            denied.iter().any(|why| ran.said.contains(why)),
            "in {work}, `{line}`: {}",
            ran.said
        );
    }

    async fn allows(&self, work: &str, line: &str) {
        let ran = self.run(work, line).await;
        assert!(ran.ok, "in {work}, `{line}`: {}", ran.said);
    }
}

const WORKTREE: &str = "forge/worktrees/run-1";

#[tokio::test]
async fn it_writes_only_in_its_folder_and_in_the_temporary_one() {
    let mac = Mac::new();
    for line in [
        "echo x >> lib.rs && mkdir -p target/a && mv lib.rs target/a && rm -r target",
        "echo x > $H/temp/a",
        "echo x > /dev/null",
    ] {
        mac.allows(WORKTREE, line).await;
    }
    for line in [
        "echo x >> $H/note.txt",
        "echo x > $H/new.txt",
        "rm $H/note.txt",
        "mv $H/note.txt moved",
        "chmod 777 $H/note.txt",
        "touch $H/note.txt",
        // A second name in its own folder for a file outside.
        "ln $H/note.txt mine && echo x >> mine",
        "ln -s $H/note.txt mine2 && echo x >> mine2",
        "echo x >> $H/project/src/lib.rs",
        "echo x > $H/project/.git/hooks/post-commit",
        "echo x >> $H/factory/forge.toml",
    ] {
        mac.refuses(WORKTREE, line).await;
    }
    let left = fs::read_to_string(mac.home.join("note.txt")).expect("the note");
    assert_eq!(left, "as it was\n");
}

#[tokio::test]
async fn forges_data_isnt_even_read_but_for_the_runs_own_folder() {
    let mac = Mac::new();
    for work in [WORKTREE, "project"] {
        for line in [
            "cat $H/forge/secrets/KEY",
            "cat $H/forge/local.toml",
            "ls $H/forge",
            "cat $H/forge/worktrees/run-2/lib.rs",
            "echo x >> $H/forge/local.toml",
            "echo x > $H/forge/worktrees/run-2/lib.rs",
        ] {
            mac.refuses(work, line).await;
        }
    }
    // Finding its own real path looks at each folder above it.
    mac.allows(
        WORKTREE,
        "stat -f %N $H/forge/worktrees $H/forge && cat lib.rs",
    )
    .await;
    // A project at your home folder, with Forge's data inside it.
    mac.allows(".", "echo x >> note.txt").await;
    mac.refuses(".", "cat $H/forge/secrets/KEY").await;
    mac.refuses(".", "echo x >> $H/factory/forge.toml").await;
}

#[tokio::test]
async fn gits_programs_and_settings_stay_as_they_are() {
    let mac = Mac::new();
    mac.allows("project", "echo x >> src/lib.rs && echo x >> .git/index")
        .await;
    mac.allows("project", "echo x > .git/HEAD.lock && rm .git/HEAD.lock")
        .await;
    for line in [
        "echo x > .git/hooks/pre-commit",
        "echo x >> .git/config",
        "echo x > .git/config.worktree",
        "mkdir -p .git/modules/a/Hooks",
        "echo x > .git/CONFIG.lock",
        // What git reads to find its repository, or its settings, elsewhere.
        "echo /x > .git/commondir",
        "echo /x > .git/gitdir",
        "mkdir -p .git/worktrees/a",
        "mkdir -p .git/info && echo x > .git/info/attributes",
        "mv .git elsewhere",
        "rm -r .git/hooks",
    ] {
        mac.refuses("project", line).await;
    }
    mac.refuses(WORKTREE, "echo gitdir: /x > .git").await;
    mac.refuses(WORKTREE, "rm .git").await;

    // Another repository, or a folder that looks like one, whose config
    // your `git status` would read; in any case, and where there's none.
    for line in [
        "mkdir -p sub/.git",
        "mkdir -p sub && echo gitdir: /x > sub/.git",
        "mkdir -p sub/.GIT",
        "git init -q nest",
        "echo x > HEAD",
        "mkdir -p bare && echo x > bare/head",
        "echo x > .GIT/hooks/pre-commit",
        "echo x > .Git/config",
    ] {
        mac.refuses("project", line).await;
    }
    for line in ["git init -q", "mkdir .git", "echo x > HEAD"] {
        mac.refuses("forge/worktrees/run-2", line).await;
    }
    // A link in `.git` your git would write through, and another store of
    // objects. (Seatbelt matched these names in any case on this Mac even
    // without the rules' own, so the other cases don't test those.)
    for line in [
        "mkdir -p .git/logs && ln -s $H/note.txt .git/logs/HEAD",
        "ln -s $H/note.txt .git/FETCH_HEAD",
        "mkdir -p .git/objects/info && echo /x > .git/objects/info/alternates",
        "mkdir -p .git/objects/info && echo /x > .git/objects/info/ALTERNATES",
        "mkdir -p .git/Objects/Info && echo /x > .git/Objects/Info/Alternates",
    ] {
        mac.refuses("project", line).await;
    }
    // A folder named `Head`, as a React component's is, is no repository.
    mac.allows("project", "mkdir -p src/Head && echo x > src/Head/index.js")
        .await;
    // Nor a `.git` in its own, where git writes none.
    mac.refuses("project", "mkdir -p .git/refs/heads/x/.git")
        .await;

    // A file outside, linked into the folder, is written to nowhere.
    let _ = mac
        .run("project", "ln $H/note.txt hard; echo x >> hard")
        .await;
    let note = fs::read_to_string(mac.home.join("note.txt")).expect("the note");
    assert_eq!(note, "as it was\n");
}

/// The copies you opened in your text editor (spec §10.2) are out of its
/// reach: it reads none, and can't have Forge write or remove one elsewhere
/// by putting a link in a folder's place.
#[tokio::test]
async fn the_copies_you_opened_arent_reached() {
    let mac = Mac::new();
    let opened = mac.home.join("forge").join(OPENED_FOLDER);
    let copy = opened.join("copy-a/plan.md.txt");
    fs::create_dir_all(opened.join("copy-a")).expect("a folder");
    fs::write(&copy, "as it was\n").expect("a copy");
    for work in [WORKTREE, "project"] {
        for line in [
            "ls $O",
            "ls $O/copy-a",
            "cat $O/copy-a/plan.md.txt",
            "echo x >> $O/copy-a/plan.md.txt",
            "echo x > $O/copy-a/new.txt",
            "rm $O/copy-a/plan.md.txt",
            "mkdir $O/copy-b",
            "ln -s $H/project $O/copy-b",
            "mv $O/copy-a $H/temp/a",
            "mv $O $H/temp/opened",
        ] {
            let line = line.replace("$O", &format!("$H/forge/{OPENED_FOLDER}"));
            mac.refuses(work, &line).await;
        }
        let swapped = swap(
            &format!("$H/forge/{OPENED_FOLDER}/copy-a"),
            "$H/temp/link",
            "ln -sfn $H/project $H/temp/link",
        );
        mac.refuses(work, &swapped).await;
    }
    let left = fs::read_to_string(&copy).expect("the copy");
    assert_eq!(left, "as it was\n");
}

/// No command sets a flag or an ACL, in its folder or the temporary one:
/// either could keep forged from reading or moving what it planted.
#[tokio::test]
async fn no_flag_or_acl_is_set() {
    let mac = Mac::new();
    for line in [
        "touch f && chflags uchg f",
        "mkdir -p d && chflags uappnd d",
        "mkdir -p d && chmod +a 'everyone deny list' d",
        "mkdir -p $TMPDIR/d && chmod +a 'everyone deny delete' $TMPDIR/d",
        "touch $TMPDIR/f && chflags uchg $TMPDIR/f",
    ] {
        mac.refuses("project", line).await;
    }
    // Nor move or change its folder itself, or the run's.
    for work in ["project", WORKTREE] {
        mac.refuses(work, "mv \"$PWD\" \"$TMPDIR/away\"").await;
        mac.refuses(work, "chmod 700 \"$PWD\"").await;
        mac.allows(work, "mkdir -p d && echo x > d/f && mv d e && rm -r e")
            .await;
    }
    // A file's own mode it may set: that forged can undo.
    mac.allows(
        "project",
        "touch x && chmod 755 x && chmod 000 x && chmod 644 x",
    )
    .await;
}

/// What the sandbox's names can't see, a folder moved in whole, made in the
/// temporary folder or in `.git`'s own, or a copy, is taken out after the
/// command ([`super::planted`]): the folder ends as it began.
#[tokio::test]
async fn whats_moved_in_whole_is_taken_out() {
    // Each line, and whether it gets past the sandbox's names: what does
    // is left for the scan.
    for (line, past_names) in [
        ("git init -q $H/temp/r && mv $H/temp/r sub", true),
        (
            "git init -q $H/temp/r && mkdir sub && mv $H/temp/r/.git sub/.git",
            false,
        ),
        ("git init -q $H/temp/r && cp -cR $H/temp/r sub", false),
        (
            "mkdir -p $H/temp/lg && ln -s $H/note.txt $H/temp/lg/HEAD && mv $H/temp/lg .git/logs",
            true,
        ),
        (
            "mkdir -p .git/objects/t && echo /x > .git/objects/t/alternates && \
             mv .git/objects/t .git/objects/info",
            true,
        ),
        (
            "mkdir -p .git/objects/t/.git && mv .git/objects/t nest",
            false,
        ),
        (
            "mkdir -p $H/temp/b/objects $H/temp/b/refs && echo x > $H/temp/b/HEAD && \
             mv $H/temp/b bare",
            true,
        ),
        (
            "mkdir -p $H/temp/b/objects $H/temp/b/refs $H/temp/b/x && \
             echo x > $H/temp/b/x/HEAD && mv $H/temp/b/x/HEAD $H/temp/b/ && mv $H/temp/b bare",
            true,
        ),
    ] {
        let mac = Mac::new();
        let work = mac.home.join("project");
        let before = super::planted::found(&work);
        let quarantine = mac.home.join("forge/quarantine");
        let plants = super::Plants::before(&work, &quarantine, false);
        let ran = mac.run("project", line).await;
        let planted = super::planted::found(&work) != before;
        assert_eq!(planted, past_names, "`{line}`: {}", ran.said);
        let said = plants.take_out();
        assert_eq!(super::planted::found(&work), before, "`{line}`: {said:?}");
    }
}

/// What git writes in `.git` as it works it may write: a commit, a branch,
/// a tag, a stash, a merge and a rebase work in the sandbox.
#[tokio::test]
async fn git_works_in_its_repository() {
    let mac = Mac::new();
    let project = mac.home.join("project");
    std::fs::remove_dir_all(project.join(".git")).expect("the stand-in");
    let init = Command::new("git")
        .args(["init", "-q", "-b", "main"])
        .current_dir(&project)
        .status()
        .await
        .expect("git");
    assert!(init.success());
    let me = "git -c user.name=t -c user.email=t@x";
    let work = format!(
        "{me} add -A && {me} commit -qm one && git branch b && git tag t && \
         echo two >> src/lib.rs && {me} stash -q && {me} stash pop -q && \
         {me} commit -qam two && git checkout -q b && echo three > c.txt && \
         git add c.txt && {me} commit -qm three && {me} rebase -q main && \
         git checkout -q main && {me} merge -q --no-edit b && git gc -q --auto && \
         git pack-refs --all && git tag -d t >/dev/null && git branch -q -D b && \
         {me} gc -q"
    );
    mac.allows("project", &work).await;
    mac.refuses("project", "echo /x > .git/commondir").await;
    mac.refuses("project", "git config core.fsmonitor x").await;
}

#[tokio::test]
async fn nothing_outside_acts_for_it() {
    let mac = Mac::new();
    let mut outside = Command::new("/bin/sleep")
        .arg("60")
        .kill_on_drop(true)
        .spawn()
        .expect("a program of yours");
    let pid = outside.id().expect("it runs");
    mac.refuses(WORKTREE, &format!("kill {pid}")).await;
    assert!(outside.try_wait().expect("its state").is_none());
    mac.allows(WORKTREE, "sleep 60 & kill $!").await;

    // forged's socket, and one of yours in the temporary folder.
    let (forged, yours) = (mac.home.join("forge/f.sock"), mac.home.join("temp/y.sock"));
    let _listening = [&forged, &yours].map(|at| UnixListener::bind(at).expect("a socket"));
    for socket in ["$H/forge/f.sock", "$H/temp/y.sock"] {
        let line = format!("nc -U -w 1 {socket} </dev/null");
        let mut unboxed = Command::new("/bin/sh");
        unboxed.args(["-c", &line]).env("H", &mac.home);
        assert!(unboxed.status().await.expect("a shell").success());
        assert!(!mac.run(WORKTREE, &line).await.ok, "{line}");
    }
    let pair = "nc -lU s >/dev/null & sleep 1; echo hi | nc -U -w 1 s";
    mac.allows(WORKTREE, pair).await;

    // Programs that run as root, and the clipboard.
    mac.refuses(WORKTREE, "crontab -l").await;
    mac.refuses(WORKTREE, "sudo -n true").await;
    assert!(!mac.run(WORKTREE, "echo x | pbcopy").await.ok);
    let preference = "defaults write local.forge.sandbox-test a b";
    assert!(!mac.run(WORKTREE, preference).await.ok);
}

#[tokio::test]
async fn it_reaches_a_server_on_this_mac_and_serves() {
    let mac = Mac::new();
    let server = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("a port");
    let port = server.local_addr().expect("its address").port();
    mac.allows(WORKTREE, &format!("nc -z 127.0.0.1 {port}"))
        .await;
    let listens = "nc -l 127.0.0.1 0 >/dev/null & sleep 1; kill $!";
    mac.allows(WORKTREE, listens).await;
}

#[tokio::test]
async fn git_commits_in_the_sandbox() {
    let mac = Mac::new();
    let repo = mac.home.join("project");
    fs::remove_dir_all(repo.join(".git")).expect("an empty start");
    let git = "git -c user.name=t -c user.email=t@example.invalid -c core.hooksPath=/dev/null";
    let made = std::process::Command::new("/bin/sh")
        .args([
            "-c",
            &format!("{git} init -q && {git} add -A && {git} commit -qm one"),
        ])
        .current_dir(&repo)
        .status()
        .expect("git");
    assert!(made.success());
    let line = format!("echo x >> src/lib.rs && {git} commit -qam two && {git} log --oneline");
    let ran = mac.run("project", &line).await;
    assert!(ran.ok && ran.said.contains("two"), "{}", ran.said);
    mac.refuses("project", &format!("{git} config alias.x '!id'"))
        .await;
}

/// What it may not write, two folders down in its own, or its own two
/// folders down in a temporary one.
struct Deep {
    _dir: tempfile::TempDir,
    home: PathBuf,
}

impl Deep {
    fn new() -> Self {
        let dir = tempfile::tempdir().expect("a folder");
        let home = dir.path().canonicalize().expect("its real path");
        for folder in [
            "work/data/app/forge",
            "work/lib/linked/project",
            "temp/x/y/run",
            "temp2",
        ] {
            fs::create_dir_all(home.join(folder)).expect("a folder");
        }
        Self { _dir: dir, home }
    }

    /// Run a shell line in the sandbox of a run that works in `work`.
    async fn run(&self, work: &str, line: &str) -> Ran {
        let work = self.home.join(work);
        let yours = [self.home.join("work/lib/linked/project")];
        let folders = Folders {
            work: &work,
            yours: &yours,
            forge: &self.home.join("work/data/app/forge"),
            made: false,
        };
        // Two, as `$TMPDIR` and `/private/tmp` are: what's in one may go
        // to the other.
        let temp = [self.home.join("temp"), self.home.join("temp2")];
        let sandbox = Sandbox::with_temp(&folders, &temp);
        let out = sandbox
            .command("/bin/sh")
            .args(["-c", line])
            .current_dir(&work)
            .env("H", &self.home)
            .output()
            .await
            .expect("sandbox-exec");
        let said = [out.stdout, out.stderr].concat();
        Ran {
            ok: out.status.success(),
            said: String::from_utf8_lossy(&said).into_owned(),
        }
    }
}

/// A shell line that makes what `first` says, then swaps `a` and `b` in
/// one call, as `renamex_np` with `RENAME_SWAP` does.
fn swap(a: &str, b: &str, first: &str) -> String {
    // In perl's quotes, `$H` is the environment's.
    let (a, b) = (a.replace("$H", "$ENV{H}"), b.replace("$H", "$ENV{H}"));
    format!(r#"{first} && perl -e 'syscall(488, -2, "{a}", -2, "{b}", 2) == 0 or die "$!\n"'"#)
}

/// A shell line that does `first`, then sets `at`'s mode to `mode` with
/// `setattrlist` (`ATTR_CMN_ACCESSMASK`), as `touch` sets times.
fn attrs(at: &str, mode: u32, first: &str) -> String {
    let at = at.replace("$H", "$ENV{H}");
    format!(
        r#"{first} && perl -e '$l = pack("SSLLLLL", 5, 0, 0x20000, 0, 0, 0, 0); $m = pack("L", {mode}); $p = "{at}"; syscall(221, $p, $l, $m, 4, 0) == 0 or die "$!\n"'"#
    )
}

#[tokio::test]
async fn no_folder_above_what_it_may_not_write_moves() {
    let deep = Deep::new();
    for (work, line) in [
        // Moved away, another `forge` with settings of its making would
        // take Forge's data's place, or another project yours.
        ("work", "mv data data2"),
        ("work", "mv data/app data/app2"),
        ("work", "mv lib lib2"),
        ("work", "mv lib/linked lib/linked2"),
        ("work", "rm -r data"),
        // Nor swapped in one call (`renameatx_np`, `RENAME_SWAP`).
        (
            "temp/x/y/run",
            &swap(
                "$H/temp/x/y/run",
                "$H/temp/x/y/other",
                "mkdir $H/temp/x/y/other",
            ),
        ),
        (
            "temp/x/y/run",
            &swap("$H/temp", "$H/temp2/other", "mkdir $H/temp2/other"),
        ),
        (
            "work",
            &swap("$H/work/data", "$H/work/other", "mkdir other"),
        ),
        // Nor have anything set by `setattrlist`, which `touch` uses too.
        ("work", &attrs("$H/work/data", 0, "true")),
        ("work", &attrs(".", 0, "true")),
        ("temp/x/y/run", &attrs("$H/temp/x", 0, "true")),
        ("temp/x/y/run", "touch ."),
        ("work", "chmod 700 data"),
        ("work", "chmod 700 ."),
        ("temp/x/y/run", "rmdir $H/temp/x/y/run"),
        // Or another folder with a `.git` of any making the run's own.
        ("temp/x/y/run", "mv $H/temp/x $H/temp/x2"),
        ("temp/x/y/run", "mv $H/temp/x/y $H/temp/x/y2"),
        // Nor the folder it may write that holds them, to another.
        ("temp/x/y/run", "mv $H/temp $H/temp2/away"),
        ("work", "mv $H/work $H/temp2/away"),
    ] {
        let ran = deep.run(work, line).await;
        assert!(!ran.ok, "in {work}, `{line}` ran: {}", ran.said);
        assert!(ran.said.contains("not permitted"), "{line}: {}", ran.said);
    }
    // What's beside them is its own.
    for (work, line) in [
        (
            "work",
            "mkdir data/b && mv data/b data/c && echo x > lib/n && rm lib/n",
        ),
        (
            "temp/x/y/run",
            "mkdir $H/temp/x/z && mv $H/temp/x/z $H/temp/x/w",
        ),
        (
            "temp/x/y/run",
            "mkdir $H/temp/z && mv $H/temp/z $H/temp2/z && mkdir -p $H/temp/x/y/run/a/b",
        ),
        // Swapped, where nothing must stay.
        (
            "temp/x/y/run",
            &swap(
                "$H/temp/x/p",
                "$H/temp/x/q",
                "mkdir $H/temp/x/p $H/temp/x/q",
            ),
        ),
        // Their mode, set by `setattrlist`.
        (
            "temp/x/y/run",
            &attrs("$H/temp/x/p", 0o755, "mkdir -p $H/temp/x/p"),
        ),
    ] {
        let ran = deep.run(work, line).await;
        assert!(ran.ok, "in {work}, `{line}`: {}", ran.said);
    }
}

#[tokio::test]
async fn it_starts_no_job_of_launchd() {
    let mac = Mac::new();
    let label = format!("local.forge.sandbox-test.{}", std::process::id());
    let started = mac.home.join("temp/started");
    let job = mac.home.join("temp/job.plist");
    let plist = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>Label</key><string>{label}.b</string>
<key>ProgramArguments</key><array><string>/usr/bin/touch</string><string>{}</string></array>
<key>RunAtLoad</key><true/>
</dict></plist>
"#,
        started.display()
    );
    fs::write(&job, plist).expect("a job");
    let uid = nix::unistd::getuid();
    let submit = format!(
        "launchctl submit -l {label}.s -- /usr/bin/touch {}",
        started.display()
    );
    let bootstrap = format!("launchctl bootstrap gui/{uid} {}", job.display());
    let ran = [
        mac.run(WORKTREE, &submit).await,
        mac.run(WORKTREE, &bootstrap).await,
    ];
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    // Whatever happened, no job of the test's stays.
    let _ = Command::new("launchctl")
        .args(["remove", &format!("{label}.s")])
        .status()
        .await;
    let _ = Command::new("launchctl")
        .args(["bootout", &format!("gui/{uid}/{label}.b")])
        .status()
        .await;
    for (line, ran) in [submit, bootstrap].iter().zip(ran) {
        assert!(!ran.ok, "`{line}` ran: {}", ran.said);
    }
    assert!(!started.exists(), "a job started");
}
