//! Whose run a commit is, when bots commit and routines watch (ADR 13).

use crate::harness::{self, Daemon, MAC, command, event, eventually, git, next_event, runs};
use crate::routines::{MANY_LOOKS, commit, seen, seen_in, started, with};
use forge_llm::FakeTurn;
use forge_proto::EventRecord;
use std::path::Path;

/// A command that says it's under way with the file `begun` where it runs,
/// and stays so until that's gone: see [`repo`].
const HELD: &str = "./held.sh";

/// The rule that lets a bot run it.
const HELD_OK: &str = "[{ rule = \"./held.sh\", mode = \"always\" }]";

/// A project with one commit and the program [`HELD`] runs.
fn repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("a project");
    crate::git::repo(dir.path());
    let holds = "touch begun\nwhile [ -e begun ]; do sleep 0.05; done";
    crate::copies::program(dir.path(), "held.sh", holds);
    dir
}

/// Let the [`HELD`] command that runs in `dir` end.
fn release(dir: &Path) {
    std::fs::remove_file(dir.join("begun")).expect("it was under way");
}

/// Two routines on commit, one for each of two bots, and a developer
/// that may commit, and run [`HELD`], whose first turn runs `line`.
async fn two_reviewers(line: &str) -> Daemon {
    let on_commit = |bot: &str| {
        format!(
            "[trigger]\non = \"commit\"\n\n[action]\nbot = \"{bot}\"\ninstruction = \"Review it.\"\n"
        )
    };
    let files = [
        ("dev-review", on_commit("developer")),
        ("po-review", on_commit("lead")),
    ];
    let commits = format!("{}\ncommands = {HELD_OK}", crate::git::GIT_OPEN);
    let turns = std::iter::once(command(line))
        .chain(std::iter::repeat_with(|| FakeTurn::text("Done.")).take(8));
    Daemon::start_with(turns, move |factory| {
        let files: Vec<(&str, &str)> = files.iter().map(|(n, f)| (*n, f.as_str())).collect();
        with(MAC, &files)(factory);
        harness::bot_toml(factory, "developer", &commits);
    })
    .await
}

/// The depth and parent of run `number`.
pub async fn lineage(d: &Daemon, number: u64) -> (i64, Option<String>) {
    let number = i64::try_from(number).expect("a number");
    let read = move |c: &forge_store::Connection| {
        let sql = "SELECT depth, parent_id FROM runs WHERE number = ?1";
        Ok(c.query_row(sql, [number], |r| Ok((r.get(0)?, r.get(1)?)))?)
    };
    d.store().read(read).await.expect("read")
}

/// A commit a bot's run made is that run's (ADR 13), whatever its words:
/// a routine of the same bot skips it, and another bot's run is a
/// child of it, one deeper. One of yours starts both, as roots.
#[tokio::test(flavor = "multi_thread")]
async fn a_commit_a_run_made_leads_on_from_it() {
    let d = two_reviewers("git commit -q --allow-empty -m mine").await;
    let dir = tempfile::tempdir().expect("a project");
    crate::git::repo(dir.path());
    let root = d.link(dir.path()).await;
    seen(&d).await;
    let (client, mut notes) = d.watcher().await;
    harness::post(&client, "all", "@developer commit").await;
    let review = started(&client, &mut notes, "po-review").await;
    let (depth, parent) = lineage(&d, review.number).await;
    let all = runs(&client).await;
    let made = all
        .iter()
        .find(|r| r.bot == "developer")
        .expect("the developer's");
    assert_eq!((depth, parent.as_deref()), (1, Some(made.id.as_str())));
    tokio::time::sleep(MANY_LOOKS).await;
    assert_eq!(
        runs(&client).await.len(),
        2,
        "the developer's own skipped it"
    );

    commit(&root, "b.txt", "yours\n");
    let mut roots = Vec::new();
    for _ in 0..2 {
        let queued = next_event(&mut notes, "a review", |e: &EventRecord| {
            e.kind == "run.queued" && e.data["routine"].is_string()
        })
        .await;
        roots.push(queued.data["run"].as_u64().expect("its number"));
    }
    for number in roots {
        assert_eq!(lineage(&d, number).await, (0, None));
    }
}

/// A run whose moves couldn't be known is taken for the mover of what the
/// next look of each kind sees; that look ends it, though it sees nothing,
/// and a commit of yours after it starts both reviews, as roots.
#[tokio::test(flavor = "multi_thread")]
async fn a_mark_ends_at_the_next_look_though_nothing_moved() {
    let d = two_reviewers("git status").await;
    let dir = tempfile::tempdir().expect("a project");
    crate::git::repo(dir.path());
    let root = d.link(dir.path()).await;
    seen(&d).await;
    let (client, mut notes) = d.watcher().await;
    let run = harness::run_to_end(&client, &mut notes, "@developer look", "completed").await;
    // Each look from now on has nothing new to take.
    tokio::time::sleep(MANY_LOOKS).await;
    let id = run.run.id.clone();
    let unsettle = move |tx: &mut forge_store::Tx<'_>| forge_store::run_moves::unsettle(tx, &id);
    d.store().write(0, unsettle).await.expect("marked");
    let store = d.store();
    eventually("the looks end it", async || {
        let marks = store.read(forge_store::run_moves::marks).await;
        marks.expect("read").is_empty().then_some(())
    })
    .await;

    commit(&root, "b.txt", "yours\n");
    for _ in 0..2 {
        let queued = next_event(&mut notes, "a review", |e: &EventRecord| {
            e.kind == "run.queued" && e.data["routine"].is_string()
        })
        .await;
        let number = queued.data["run"].as_u64().expect("its number");
        assert_eq!(lineage(&d, number).await, (0, None));
    }
}

/// A commit seen while the command that made it still runs is that run's
/// too: its move isn't written yet, but its command is under way.
#[tokio::test(flavor = "multi_thread")]
async fn a_commit_seen_while_its_command_runs_is_its_runs() {
    let line = format!("git commit -q --allow-empty -m mine && {HELD}");
    let d = two_reviewers(&line).await;
    let dir = repo();
    let root = d.link(dir.path()).await;
    seen(&d).await;
    let (client, mut notes) = d.watcher().await;
    harness::post(&client, "all", "@developer commit").await;
    let queued = next_event(&mut notes, "a review", |e: &EventRecord| {
        e.kind == "run.queued" && e.data["routine"].is_string()
    })
    .await;
    assert_eq!(queued.data["routine"], "po-review");
    let number = queued.data["run"].as_u64().expect("its number");
    let (depth, parent) = lineage(&d, number).await;
    assert_eq!(depth, 1);
    assert!(parent.is_some());
    // The commit may have been seen before the program began.
    eventually("its command is under way", async || {
        root.join("begun").exists().then_some(())
    })
    .await;
    release(&root);
    event(&mut notes, "run.completed", "run:1").await;
    tokio::time::sleep(MANY_LOOKS).await;
    let reviews = runs(&client).await;
    assert_eq!(
        reviews.len(),
        2,
        "the developer's own skipped it: {reviews:?}"
    );
}

/// A commit of yours while an automated run's command runs is yours: that
/// command, sandboxed in a worktree Forge made, can't move your refs, so
/// the developer's review of it starts, as a root.
#[tokio::test(flavor = "multi_thread")]
async fn a_commit_while_a_sandboxed_command_runs_is_yours() {
    let on_commit = "[trigger]\non = \"commit\"\n\n[action]\nbot = \"developer\"\ninstruction = \"Review it.\"\n";
    let holds = format!("[permissions]\ncommands = {HELD_OK}");
    let turns = std::iter::once(command(HELD))
        .chain(std::iter::repeat_with(|| FakeTurn::text("Done.")).take(4));
    let d = Daemon::start_with(turns, move |factory| {
        with(MAC, &[("dev-review", on_commit)])(factory);
        harness::bot_toml(factory, "developer", &holds);
    })
    .await;
    let dir = repo();
    let root = d.link(dir.path()).await;
    seen(&d).await;
    let (_client, mut notes) = d.watcher().await;
    commit(&root, "a.txt", "first\n");
    let first = next_event(&mut notes, "a review", |e: &EventRecord| {
        e.kind == "run.queued" && e.data["routine"] == "dev-review"
    })
    .await;
    let first = first.data["run"].as_u64();
    let worktrees = d.factory_data().join("worktrees");
    let held = eventually("its command is under way", async || {
        let there = std::fs::read_dir(&worktrees).ok()?.flatten();
        let mut there = there.map(|at| at.path());
        there.find(|at| at.join("begun").exists())
    })
    .await;
    commit(&root, "b.txt", "second\n");
    let queued = next_event(&mut notes, "a second review", |e: &EventRecord| {
        e.kind == "run.queued" && e.data["run"].as_u64() != first
    })
    .await;
    let number = queued.data["run"].as_u64().expect("its number");
    assert_eq!(lineage(&d, number).await, (0, None));
    release(&held);
}

/// A commit of yours while an interactive run's command runs is taken for
/// that run's: in your checkout it could have made it (ADR 13). The bot's
/// own review skips it; another's leads on from the run.
#[tokio::test(flavor = "multi_thread")]
async fn a_commit_while_your_bots_command_runs_is_taken_for_its() {
    let d = two_reviewers(HELD).await;
    let dir = repo();
    let root = d.link(dir.path()).await;
    seen(&d).await;
    let (client, mut notes) = d.watcher().await;
    harness::post(&client, "all", "@developer wait").await;
    let begun = root.join("begun");
    eventually("its command is under way", async || {
        begun.exists().then_some(())
    })
    .await;
    commit(&root, "b.txt", "yours\n");
    let review = started(&client, &mut notes, "po-review").await;
    let (depth, parent) = lineage(&d, review.number).await;
    assert_eq!(depth, 1);
    assert!(parent.is_some());
    release(&root);
    event(&mut notes, "run.completed", "run:1").await;
    tokio::time::sleep(MANY_LOOKS).await;
    assert_eq!(
        runs(&client).await.len(),
        2,
        "the developer's own skipped it"
    );
}

/// A run's commit seen from another project of the same repository is the
/// run's, by what its command line recorded alone: no run in that project
/// had a command under way.
#[tokio::test(flavor = "multi_thread")]
async fn a_commit_is_its_runs_seen_from_another_project_of_its_repository() {
    let on_commit = |bot: &str| {
        format!(
            "[trigger]\non = \"commit\"\nproject = \"web\"\n\n[action]\nbot = \"{bot}\"\n\
             instruction = \"Review it.\"\n"
        )
    };
    let files = [
        ("dev-review", on_commit("developer")),
        ("po-review", on_commit("lead")),
    ];
    let turns = std::iter::once(command("git commit -q --allow-empty -m mine"))
        .chain(std::iter::repeat_with(|| FakeTurn::text("Done.")).take(8));
    let d = Daemon::start_with(turns, move |factory| {
        let files: Vec<(&str, &str)> = files.iter().map(|(n, f)| (*n, f.as_str())).collect();
        with(MAC, &files)(factory);
        harness::bot_toml(factory, "developer", crate::git::GIT_OPEN);
    })
    .await;
    let repo = tempfile::tempdir().expect("a repository");
    crate::git::repo(repo.path());
    for part in ["api", "web"] {
        forge_testkit::write(repo.path(), &format!("{part}/README"), part);
    }
    git(repo.path(), &["add", "-A"]);
    git(repo.path(), &["commit", "-qm", "parts"]);
    // The developer's run is for the main one, which works in `api`.
    d.link(&repo.path().join("api")).await;
    let client = d.client().await;
    harness::link_folder(&client, "web", &repo.path().join("web")).await;
    harness::make_project(&client, "web", Some("web")).await;
    seen_in(&d, "web").await;
    let (client, mut notes) = d.watcher().await;
    harness::post(&client, "all", "@developer commit").await;
    let review = started(&client, &mut notes, "po-review").await;
    let (depth, parent) = lineage(&d, review.number).await;
    assert_eq!(depth, 1);
    assert!(parent.is_some());
    tokio::time::sleep(MANY_LOOKS).await;
    assert_eq!(
        runs(&client).await.len(),
        2,
        "the developer's own skipped it"
    );
}
