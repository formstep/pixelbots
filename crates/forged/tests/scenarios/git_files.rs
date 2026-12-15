//! The files git opens itself (spec §8.6): checked on disk like a file
//! tool's, from the folder git runs in and from the repository's top.

use crate::git::{GIT_OPEN, repo};
use crate::harness::{Daemon, bot_toml, command, git, last_results, run_to_end};
use forge_llm::FakeTurn;
use std::path::Path;
use std::process::Command;

#[tokio::test(flavor = "multi_thread")]
async fn a_file_git_opens_is_checked_like_a_file_tools() {
    let turns = [
        command("git hash-object -w link/secret"),
        command("git commit -F link/secret"),
        // A repository can be a folder too.
        command("git fetch link main"),
        // From the folder it runs in, as git opens it.
        FakeTurn::call(
            "",
            "run_command",
            &serde_json::json!({ "command": "git hash-object -w away/secret", "cwd": "sub" }),
        ),
        command("git hash-object a.txt"),
        FakeTurn::text("Done."),
    ];
    let d = Daemon::start_with(turns, |f| bot_toml(f, "developer", GIT_OPEN)).await;
    let dir = tempfile::tempdir().unwrap();
    repo(dir.path());
    let outside = tempfile::tempdir().unwrap();
    forge_testkit::write(outside.path(), "secret", "TOPSECRET\n");
    std::os::unix::fs::symlink(outside.path(), dir.path().join("link")).unwrap();
    std::fs::create_dir(dir.path().join("sub")).unwrap();
    std::os::unix::fs::symlink(outside.path(), dir.path().join("sub/away")).unwrap();
    let root = d.link(dir.path()).await;
    let head = git(&root, &["rev-parse", "HEAD"]);
    let (client, mut notes) = d.watcher().await;

    // A symlink in the project leads outside it: git would read the file.
    run_to_end(&client, &mut notes, "@developer try", "completed").await;
    let results = last_results(&d);
    assert_eq!(
        results[..4],
        [
            "`git hash-object -w link/secret`: `link/secret` is outside the workspace; nothing \
             was run.",
            "`git commit -F link/secret`: `link/secret` is outside the workspace; nothing was \
             run.",
            "`git fetch link main`: `link` is outside the workspace; nothing was run.",
            "`git hash-object -w away/secret`: `sub/away/secret` is outside the workspace; \
             nothing was run.",
        ]
    );
    assert!(results[4].contains("[exit code 0]"), "{}", results[4]);
    assert_eq!(
        git(&root, &["rev-parse", "HEAD"]),
        head,
        "nothing committed"
    );
}

/// A patch that makes `link`, a symlink to `target`.
fn symlink_patch(link: &str, target: &Path) -> String {
    format!(
        "diff --git a/{link} b/{link}\nnew file mode 120000\nindex 0000000..1111111\n\
         --- /dev/null\n+++ b/{link}\n@@ -0,0 +1 @@\n+{}\n\\ No newline at end of file\n",
        target.display()
    )
}

/// The blob of `TOPSECRET\n`.
const SECRET_BLOB: &str = "e021b4d2666559b8761ac9f88fd2e0bef9f46ff4";

#[tokio::test(flavor = "multi_thread")]
async fn a_symlink_an_earlier_command_makes_is_checked_before_git_runs() {
    let outside = tempfile::tempdir().unwrap();
    forge_testkit::write(outside.path(), "secret", "TOPSECRET\n");
    let target = outside.path().canonicalize().unwrap();
    let d = Daemon::start_with(
        [
            // `link` doesn't exist when the line is checked.
            command("git apply mk.diff ; git hash-object -w link/secret"),
            // Every command of a pipeline starts at once.
            command("git apply mk2.diff | git hash-object -w link2/secret"),
            FakeTurn::text("Done."),
        ],
        |f| bot_toml(f, "developer", GIT_OPEN),
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    repo(dir.path());
    forge_testkit::write(dir.path(), "mk.diff", &symlink_patch("link", &target));
    forge_testkit::write(dir.path(), "mk2.diff", &symlink_patch("link2", &target));
    let root = d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer try", "completed").await;
    let results = last_results(&d);
    assert!(
        root.join("link").is_symlink(),
        "the apply ran: {}",
        results[0]
    );
    assert!(
        results[0].contains("`git hash-object -w link/secret`")
            && results[0].contains("outside the workspace")
            && results[0].contains("so it wasn't run"),
        "{}",
        results[0]
    );
    assert!(
        results[1].contains("runs on its own, not in a pipeline")
            && results[1].contains("nothing was run"),
        "{}",
        results[1]
    );
    assert!(!root.join("link2").exists(), "nothing of the pipeline ran");
    let stored = Command::new("git")
        .current_dir(&root)
        .args(["cat-file", "-e", SECRET_BLOB])
        .status()
        .unwrap();
    assert!(!stored.success(), "git stored a file from outside");
}

/// A remote's name, a URL and a ref aren't files git opens, so a command
/// naming them can share a pipeline; one that opens a file still can't.
#[tokio::test(flavor = "multi_thread")]
async fn a_remote_or_a_ref_can_share_a_pipeline() {
    let d = Daemon::start_with(
        [
            command("git remote add up https://example.com/x.git | cat"),
            command("git fetch --prune origin | tail -n 1"),
            command("git push origin main | grep -c x"),
            command("git commit --allow-empty -F msg.txt | cat"),
            FakeTurn::text("Done."),
        ],
        |f| {
            bot_toml(
                f,
                "developer",
                &format!(
                    "{GIT_OPEN}\ncommands = [\n  {{ rule = \"cat\", mode = \"always\" }},\n  \
                     {{ rule = \"tail …\", mode = \"always\" }},\n  \
                     {{ rule = \"grep …\", mode = \"always\" }},\n]"
                ),
            );
        },
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    repo(dir.path());
    forge_testkit::write(dir.path(), "msg.txt", "a message\n");
    let root = d.link(dir.path()).await;
    let head = git(&root, &["rev-parse", "HEAD"]);
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer go", "completed").await;
    let results = last_results(&d);
    for (result, line) in results[..3].iter().zip([
        "git remote add up https://example.com/x.git | cat",
        "git fetch --prune origin | tail -n 1",
        "git push origin main | grep -c x",
    ]) {
        assert!(result.starts_with(&format!("$ {line}\n")), "{result}");
    }
    assert_eq!(
        git(&root, &["remote", "get-url", "up"]),
        "https://example.com/x.git"
    );
    assert_eq!(
        results[3],
        "`git commit --allow-empty -F msg.txt` opens files itself, so it runs on its own, \
         not in a pipeline; nothing was run."
    );
    assert_eq!(
        git(&root, &["rev-parse", "HEAD"]),
        head,
        "nothing committed"
    );
}

/// Run from a subfolder, some git commands open their file from the
/// repository's top folder, not the one they run in: `sub/link/secret`
/// doesn't exist, but `link/secret` leads outside. Each file is checked
/// from both.
#[tokio::test(flavor = "multi_thread")]
async fn a_file_git_opens_from_the_top_is_checked_from_there() {
    let outside = tempfile::tempdir().unwrap();
    forge_testkit::write(outside.path(), "secret", "TOPSECRET\n");
    forge_testkit::write(
        outside.path(),
        "log",
        "git bisect start\ngit bisect LEAKEDWORD HEAD\n",
    );
    let target = outside.path().canonicalize().unwrap();
    let in_sub = |line: &str| {
        FakeTurn::call(
            "",
            "run_command",
            &serde_json::json!({ "command": line, "cwd": "sub" }),
        )
    };
    let lines = [
        "git notes add -F link/secret",
        "git commit-tree -F link/secret 'HEAD^{tree}'",
        "git blame --ignore-revs-file=link/secret b.txt",
        "git blame -S link/secret b.txt",
        "git ls-files -X link/secret",
        "git bisect replay link/log",
    ];
    let turns = std::iter::once(command("git apply mk.diff"))
        .chain(lines.iter().map(|line| in_sub(line)))
        .chain([FakeTurn::text("Done.")]);
    let d = Daemon::start_with(turns, |f| bot_toml(f, "developer", GIT_OPEN)).await;
    let dir = tempfile::tempdir().unwrap();
    repo(dir.path());
    forge_testkit::write(dir.path(), "sub/b.txt", "two\n");
    git(dir.path(), &["add", "sub/b.txt"]);
    git(dir.path(), &["commit", "-qm", "two"]);
    forge_testkit::write(dir.path(), "mk.diff", &symlink_patch("link", &target));
    let root = d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer try", "completed").await;
    let results = last_results(&d);
    assert!(
        root.join("link").is_symlink(),
        "the apply ran: {}",
        results[0]
    );
    for (result, line) in results[1..].iter().zip(lines) {
        let shown = line.replace('\'', "");
        let file = if line.contains("link/log") {
            "link/log"
        } else {
            "link/secret"
        };
        assert!(
            result.contains(&format!(
                "forge: `{shown}`: `{file}` is outside the workspace, so it wasn't run"
            )) && result.ends_with("[exit code 1]"),
            "{result}"
        );
        assert!(
            !result.contains("TOPSECRET") && !result.contains("LEAKEDWORD"),
            "{result}"
        );
    }
    let notes = Command::new("git")
        .current_dir(&root)
        .args(["notes", "list"])
        .output()
        .unwrap();
    assert!(notes.stdout.is_empty(), "a file from outside became a note");
}

/// A project that is a folder inside a larger repository: a remote is
/// named, not opened, so `fetch origin` and `push origin` run (their own
/// failure is the network's, not Forge's), while a file git opens is
/// refused, since from the repository's top it's outside the project.
#[tokio::test(flavor = "multi_thread")]
async fn a_project_inside_a_larger_repository_names_its_remotes() {
    let d = Daemon::start_with(
        [
            command("git fetch origin"),
            command("git push origin main"),
            command("git commit --allow-empty -F msg.txt"),
            FakeTurn::text("Done."),
        ],
        |f| bot_toml(f, "developer", GIT_OPEN),
    )
    .await;
    let top = tempfile::tempdir().expect("a repository");
    repo(top.path());
    // Nothing listens on port 9.
    git(
        top.path(),
        &["remote", "add", "origin", "https://127.0.0.1:9/x.git"],
    );
    let project = top.path().join("project");
    forge_testkit::write(&project, "msg.txt", "a message\n");
    d.link(&project).await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer sync", "completed").await;
    let results = last_results(&d);
    for (result, line) in results[..2]
        .iter()
        .zip(["git fetch origin", "git push origin main"])
    {
        assert!(
            result.starts_with(&format!("$ {line}\n")) && !result.contains("forge:"),
            "it ran: {result}"
        );
        assert!(result.contains("127.0.0.1"), "git reached for it: {result}");
    }
    assert!(
        results[2].contains("/msg.txt` is outside the workspace, so it wasn't run"),
        "{}",
        results[2]
    );
}
