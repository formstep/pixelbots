//! A card works in its own copy of the repository (spec §7.1, ADR 46): made
//! as its first run starts, committed on the card's branch as each run
//! ends, removed once the card is done. Your checkout and other cards see
//! none of it. A forged killed in between is in `survives_kill/copies.rs`;
//! which commands git runs in a copy is decided in forge-core's
//! `git/own_branch.rs`.

use crate::card_work::{export, ready, texts};
use crate::harness::{
    Daemon, all_results, bot_toml, call, command, event, eventually, git, may_write, next_ask,
    next_ask_of, post, qa_bot, refusal, resolve, run_detail, writes,
};
use crate::move_cards::yours;
use crate::routines::{commit, project};
use forge::Client;
use forge_llm::FakeTurn;
use forge_proto::{
    ApprovalKind, Ask, CardColumn, CardCopy, CardDetail, CardInfo, CardWorks, FilesChanged,
    FolderInfo, GrantScope, Notification, code, method,
};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::sync::mpsc::UnboundedReceiver;

type Notes = UnboundedReceiver<Notification>;

async fn works(client: &Client, number: u64) -> Option<CardWorks> {
    let shown: CardDetail = call(client, method::CARD_SHOW, json!({ "number": number })).await;
    shown.works
}

pub async fn copy_of(client: &Client, number: u64) -> CardCopy {
    match works(client, number).await {
        Some(CardWorks::Copy(copy)) => copy,
        other => panic!("#{number} has no copy: {other:?}"),
    }
}

/// The folder of card `number`'s copy, which is there.
pub async fn folder_of(client: &Client, number: u64) -> PathBuf {
    let copy = copy_of(client, number).await;
    copy.folder.expect("its copy is there").into()
}

/// Your yes that the next card that asks is done.
async fn say_done(client: &Client, notes: &mut Notes) {
    let asked = next_ask_of(client, notes, ApprovalKind::Done).await;
    let yes = resolve(client, asked.id, GrantScope::Once, None).await;
    yes.expect("it's done");
}

/// Wait until card `number`'s copy is removed.
async fn gone(client: &Client, number: u64) {
    eventually("its copy goes", async || {
        copy_of(client, number).await.folder.is_none().then_some(())
    })
    .await;
}

fn log(at: &Path, branch: &str) -> String {
    git(at, &["log", "--format=%s", branch])
}

/// Wait until card `number`'s branch in `dir` has `file`, and return all it
/// has: a run's end is told as its commit is kept, before the branch has it.
async fn on_the_branch(dir: &Path, number: u64, file: &str) -> String {
    let branch = format!("forge/card-{number}");
    eventually(&format!("{file} is on {branch}"), async || {
        let files = git(dir, &["ls-tree", "-r", "--name-only", &branch]);
        files.lines().any(|had| had == file).then_some(files)
    })
    .await
}

/// A day later, wait until forged has swept: it removes what's left of a
/// copy no card has after it looked at those that are there.
async fn swept(d: &Daemon, days: u64) {
    let left = d.factory_data().join("worktrees/card-99");
    std::fs::create_dir(&left).expect("a folder");
    d.clock.sleep(Duration::from_secs(days * 24 * 3600));
    eventually("it sweeps", async || (!left.exists()).then_some(())).await;
}

/// developer may run these commands and write files without asking.
pub fn developer_runs(rules: &'static [&'static str]) -> impl FnOnce(&Path) {
    move |f| {
        let rules = rules.iter();
        let rules = rules.map(|rule| format!("{{ rule = \"{rule}\", mode = \"always\" }}"));
        let rules = rules.collect::<Vec<_>>().join(", ");
        bot_toml(
            f,
            "developer",
            &format!(
                "[permissions]\ncommands = [{rules}]\n[permissions.files]\n\
                 read = \"always\"\nwrite = \"always\""
            ),
        );
    }
}

/// Commit the program `name`, which runs `lines`, in the project `dir`.
pub fn program(dir: &Path, name: &str, lines: &str) {
    forge_testkit::write(dir, name, &format!("#!/bin/sh\n{lines}\n"));
    let runs = std::os::unix::fs::PermissionsExt::from_mode(0o755);
    std::fs::set_permissions(dir.join(name), runs).expect("it may run");
    git(dir, &["add", name]);
    git(dir, &["commit", "-qm", name]);
}

/// Two cards at once in one repository: neither sees what the other does,
/// nor does your checkout, what you haven't committed is in neither, and
/// each card's work is on its own branch as its run ends.
#[tokio::test(flavor = "multi_thread")]
async fn two_cards_work_beside_each_other_and_beside_you() {
    let turns = [
        writes("src/csv.rs", "csv\n"),
        command("true one"),
        writes("src/pdf.rs", "pdf\n"),
        command("true two"),
        FakeTurn::text("Exports CSV."),
        FakeTurn::text("Exports PDF."),
    ];
    let d = Daemon::start_with(turns, |f| {
        may_write(f);
        qa_bot(f);
        crate::harness::file_permissions(f, "qa", "read = \"always\"\nwrite = \"always\"");
    })
    .await;
    let dir = project();
    forge_testkit::write(dir.path(), "src/lib.rs", "fn yours() {}\n");
    forge_testkit::write(dir.path(), "new.txt", "yours\n");
    let was = git(dir.path(), &["status", "--porcelain"]);
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    export(&client).await;
    yours(
        &client,
        "Export PDF",
        json!({ "assignee": { "bot": "qa" } }),
    )
    .await;
    let mut asks = Vec::new();
    for number in [1, 2] {
        let card = crate::move_cards::card(&client, number).await;
        ready(&client, &card).await;
        asks.push(next_ask(&mut notes).await);
    }

    let (one, two) = (folder_of(&client, 1).await, folder_of(&client, 2).await);
    let has = |at: &Path, file: &str| at.join(file).exists();
    assert!(has(&one, "src/csv.rs") && has(&two, "src/pdf.rs"));
    for (at, file) in [
        (one.as_path(), "src/pdf.rs"),
        (two.as_path(), "src/csv.rs"),
        (dir.path(), "src/csv.rs"),
        (dir.path(), "src/pdf.rs"),
        (one.as_path(), "new.txt"),
    ] {
        assert!(!has(at, file), "{file} in {}", at.display());
    }
    let committed = std::fs::read_to_string(one.join("src/lib.rs")).expect("the file");
    assert_eq!(committed, "fn one() {}\n", "not what you changed in it");

    let mut branches = Vec::new();
    for ask in asks {
        let no = resolve(&client, ask, GrantScope::Deny, None).await;
        no.expect("taken");
        let asked = next_ask_of(&client, &mut notes, ApprovalKind::Done).await;
        let Ask::Done(done) = asked.ask else {
            panic!("whether it's done: {asked:?}");
        };
        let branch = done.branch.expect("the branch to merge");
        branches.push((branch.name, branch.onto, branch.changed));
    }
    let branch = |n: u32| {
        let changed = FilesChanged {
            files: 1,
            added: 1,
            removed: 0,
        };
        (format!("forge/card-{n}"), "main".into(), Some(changed))
    };
    assert_eq!(branches, [branch(1), branch(2)]);
    let changed = |n: u32| {
        let range = format!("main..forge/card-{n}");
        git(
            dir.path(),
            &["log", "--format=%an %s", "--name-only", &range],
        )
    };
    on_the_branch(dir.path(), 2, "src/pdf.rs").await;
    assert_eq!(changed(1), "developer Export CSV\n\nsrc/csv.rs");
    assert_eq!(changed(2), "qa Export PDF\n\nsrc/pdf.rs");
    assert_eq!(git(dir.path(), &["status", "--porcelain"]), was);
    assert_eq!(log(dir.path(), "main"), "change src/lib.rs");
    let told = texts(&client, "#1").await;
    let says = "this card's work is done in a copy of the repository of its own: 2 files you \
                changed and didn't commit aren't in it.";
    assert_eq!(
        told.iter().filter(|text| *text == says).count(),
        1,
        "{told:?}"
    );
    let copy = copy_of(&client, 1).await;
    assert_eq!(copy.left_out_names, ["src/lib.rs", "new.txt"]);
}

/// Put card #1 in Done yourself: that brings nothing in, so its work stays
/// on its branch alone.
async fn put_in_done(client: &Client) {
    let version = crate::move_cards::card(client, 1).await.version;
    let to = json!({ "number": 1, "version": version, "column": "done" });
    let _: CardInfo = call(client, method::CARD_MOVE, to).await;
}

/// The copy stays from run to run, goes with its branch once your yes
/// brought the work in, and is made again, with the work, if the card goes
/// on.
#[tokio::test(flavor = "multi_thread")]
async fn a_copy_goes_when_its_card_is_done_and_comes_back_with_the_work() {
    let turns = [
        writes("src/csv.rs", "one\n"),
        FakeTurn::text("Exported."),
        writes("src/header.rs", "two\n"),
        FakeTurn::text("With a header."),
        writes("src/dates.rs", "three\n"),
        FakeTurn::text("With dates."),
    ];
    let d = Daemon::start_with(turns, may_write).await;
    let dir = project();
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    let card = export(&client).await;
    ready(&client, &card).await;
    event(&mut notes, "run.completed", "run:1").await;
    let at = folder_of(&client, 1).await;
    post(&client, "#1", "@developer it needs a header").await;
    event(&mut notes, "run.completed", "run:2").await;
    assert_eq!(folder_of(&client, 1).await, at);
    let first = run_detail(&client, 1).await.workspace;
    assert_eq!(first, Some(at.display().to_string()));
    assert_eq!(run_detail(&client, 2).await.workspace, first);

    say_done(&client, &mut notes).await;
    gone(&client, 1).await;
    eventually("its folder goes", async || (!at.exists()).then_some(())).await;
    // The merge, and the two commits it merged.
    let told = log(dir.path(), "main");
    let of_the_card = told.lines().filter(|subject| *subject == "Export CSV");
    assert_eq!(of_the_card.count(), 3, "{told}");
    eventually("its branch goes", async || {
        let left = git(dir.path(), &["branch", "--list", "forge/*"]);
        left.is_empty().then_some(())
    })
    .await;
    let listed = git(dir.path(), &["worktree", "list"]);
    assert_eq!(listed.lines().count(), 1, "{listed}");

    // Out of Done again, its bot goes on where it was.
    let card = crate::move_cards::card(&client, 1).await;
    ready(&client, &card).await;
    event(&mut notes, "run.completed", "run:3").await;
    assert_eq!(folder_of(&client, 1).await, at);
    assert!(at.join("src/header.rs").exists(), "from main");
    on_the_branch(dir.path(), 1, "src/dates.rs").await;
    assert_eq!(log(dir.path(), "forge/card-1").lines().count(), 5);
}

/// A card you put in Done yourself brings nothing in: its branch has the
/// work, and its bot goes on from there.
#[tokio::test(flavor = "multi_thread")]
async fn a_card_you_put_in_done_yourself_keeps_its_branch() {
    let turns = [
        writes("src/csv.rs", "one\n"),
        FakeTurn::text("Exported."),
        writes("src/dates.rs", "two\n"),
        FakeTurn::text("With dates."),
    ];
    let d = Daemon::start_with(turns, may_write).await;
    let dir = project();
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    let card = export(&client).await;
    ready(&client, &card).await;
    next_ask_of(&client, &mut notes, ApprovalKind::Done).await;
    put_in_done(&client).await;
    gone(&client, 1).await;
    assert_eq!(log(dir.path(), "main"), "change src/lib.rs");
    let card = crate::move_cards::card(&client, 1).await;
    assert_eq!(card.column, CardColumn::Done);
    ready(&client, &card).await;
    event(&mut notes, "run.completed", "run:2").await;
    let files = on_the_branch(dir.path(), 1, "src/dates.rs").await;
    assert_eq!(files, "src/csv.rs\nsrc/dates.rs\nsrc/lib.rs");
}

/// A copy that nothing ran in for 7 days goes, and the branch stays. What a
/// person left in it is committed first.
#[tokio::test(flavor = "multi_thread")]
async fn a_copy_nothing_ran_in_for_a_week_goes_and_its_work_stays() {
    let turns = [writes("src/csv.rs", "one\n"), FakeTurn::text("Exported.")];
    let d = Daemon::start_with(turns, may_write).await;
    let dir = project();
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    let card = export(&client).await;
    ready(&client, &card).await;
    event(&mut notes, "run.completed", "run:1").await;
    let at = folder_of(&client, 1).await;
    forge_testkit::write(&at, "yours.txt", "tried it\n");
    swept(&d, 6).await;
    assert!(copy_of(&client, 1).await.folder.is_some(), "6 days");
    swept(&d, 2).await;
    assert_eq!(copy_of(&client, 1).await.folder, None, "8 days");
    let files = on_the_branch(dir.path(), 1, "yours.txt").await;
    assert_eq!(files, "src/csv.rs\nsrc/lib.rs\nyours.txt");
}

/// A run that waits for you still works in its copy, however long it
/// takes: the week in which nothing ran doesn't remove it.
#[tokio::test(flavor = "multi_thread")]
async fn a_copy_that_something_works_in_stays() {
    let turns = [
        writes("src/csv.rs", "one\n"),
        command("true"),
        FakeTurn::text("Exported."),
    ];
    let d = Daemon::start_with(turns, may_write).await;
    let dir = project();
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    let card = export(&client).await;
    ready(&client, &card).await;
    next_ask(&mut notes).await;
    let at = folder_of(&client, 1).await;
    swept(&d, 8).await;
    assert_eq!(folder_of(&client, 1).await, at);
    assert!(at.join("src/csv.rs").exists());
    assert_eq!(log(dir.path(), "forge/card-1"), "change src/lib.rs");
}

/// A merge that isn't finished is its bot's to finish: what's left of it is
/// no commit of Forge's, which would have it as the card's own work.
#[tokio::test(flavor = "multi_thread")]
async fn a_merge_that_isnt_finished_is_not_committed() {
    let turns = [
        command("git merge --no-ff --no-commit yours"),
        FakeTurn::text("Merged, nearly."),
    ];
    let d = Daemon::start_with(turns, developer_runs(&["git …"])).await;
    let dir = project();
    git(dir.path(), &["config", "user.name", "Bot"]);
    git(dir.path(), &["config", "user.email", "bot@example.com"]);
    git(dir.path(), &["checkout", "-q", "-b", "yours"]);
    commit(dir.path(), "src/yours.rs", "fn yours() {}\n");
    git(dir.path(), &["checkout", "-q", "main"]);
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    let card = export(&client).await;
    ready(&client, &card).await;
    event(&mut notes, "run.completed", "run:1").await;
    let why = "a merge in its copy isn't finished";
    let copy = copy_of(&client, 1).await;
    assert_eq!(copy.not_committed.as_deref(), Some(why));
    let at = PathBuf::from(copy.folder.expect("its copy is there"));
    assert!(at.join("src/yours.rs").exists(), "it's all still there");
    git(&at, &["rev-parse", "--verify", "MERGE_HEAD"]);
    assert_eq!(log(dir.path(), "forge/card-1"), "change src/lib.rs");
}

/// Card #1 in the project `dir`, worked on and done, so its copy is gone,
/// and moved to Ready again after `then` changed something. Its second run
/// must not start; returns why.
async fn doesnt_go_on(dir: &Path, then: impl AsyncFnOnce(&Client)) -> String {
    let turns = [
        writes("src/csv.rs", "one\n"),
        FakeTurn::text("Exported."),
        FakeTurn::text("It went on."),
    ];
    let d = Daemon::start_with(turns, may_write).await;
    d.link(dir).await;
    let (client, mut notes) = d.watcher().await;
    let card = export(&client).await;
    ready(&client, &card).await;
    next_ask_of(&client, &mut notes, ApprovalKind::Done).await;
    put_in_done(&client).await;
    gone(&client, 1).await;
    on_the_branch(dir, 1, "src/csv.rs").await;
    then(&client).await;
    let card = crate::move_cards::card(&client, 1).await;
    ready(&client, &card).await;
    event(&mut notes, "run.failed", "run:2").await;
    assert_eq!(copy_of(&client, 1).await.folder, None, "none is made");
    let error = run_detail(&client, 2).await.run.error;
    error.expect("why")
}

/// Git has a branch in one worktree at a time, and yours isn't taken off it.
#[tokio::test(flavor = "multi_thread")]
async fn a_card_doesnt_go_on_while_its_branch_is_checked_out_elsewhere() {
    let dir = project();
    let why = doesnt_go_on(dir.path(), async |_| {
        git(dir.path(), &["checkout", "-q", "forge/card-1"]);
    })
    .await;
    let at = dir.path().canonicalize().expect("its real path");
    let says = format!(
        "its branch `forge/card-1` is checked out in {}; check another out there",
        at.display()
    );
    assert!(why.contains(&says), "{why}");
    let on = git(dir.path(), &["branch", "--show-current"]);
    assert_eq!(on, "forge/card-1");
}

/// Its work is in the repository it began in, even where another has a
/// branch of that name.
#[tokio::test(flavor = "multi_thread")]
async fn a_card_doesnt_go_on_in_another_folder() {
    let (dir, other) = (project(), project());
    git(other.path(), &["branch", "forge/card-1"]);
    let why = doesnt_go_on(dir.path(), async |client| {
        crate::harness::link_folder(client, "app", other.path()).await;
    })
    .await;
    let path = |dir: &Path| dir.canonicalize().expect("its real path");
    let says = format!(
        "its work is on the branch `forge/card-1` in {}, and its project works in {} now",
        path(dir.path()).display(),
        path(other.path()).display()
    );
    assert!(why.contains(&says), "{why}");
}

/// Work that's only on a branch somebody deleted isn't begun anew without a
/// word: the card says how to bring it back.
#[tokio::test(flavor = "multi_thread")]
async fn a_card_doesnt_go_on_without_its_branch_and_the_work_on_it() {
    let dir = project();
    let mut tip = String::new();
    let why = doesnt_go_on(dir.path(), async |_| {
        tip = git(dir.path(), &["rev-parse", "forge/card-1"]);
        git(dir.path(), &["branch", "-D", "forge/card-1"]);
    })
    .await;
    assert!(why.contains("its branch `forge/card-1` is gone"), "{why}");
    let back = format!("`git branch forge/card-1 {tip}`");
    assert!(why.contains(&back), "{why}");
    let branches = git(dir.path(), &["branch", "--list", "forge/*"]);
    assert_eq!(branches, "", "no other is made by its name");
}

/// Whatever a rule allows, a git command in a copy writes the card's branch
/// and no other ref: not your branches, tags or the stash, which every
/// worktree shares.
#[tokio::test(flavor = "multi_thread")]
async fn git_in_a_copy_writes_no_other_branch_tag_or_stash() {
    let refused = [
        "git stash",
        "git stash pop",
        "git branch other",
        "git branch -f main HEAD",
        "git branch -D yours",
        "git tag v1",
        "git switch yours",
        "git switch -c other",
        "git checkout -b other",
        "git checkout yours",
        "git worktree add ../other",
        "git update-ref refs/heads/main HEAD",
        "git push . HEAD:main",
        "git symbolic-ref HEAD refs/heads/yours",
    ];
    let mut turns = vec![writes("src/mine.rs", "fn two() {}\n")];
    turns.extend(refused.iter().map(|line| command(line)));
    turns.push(command("git add src/mine.rs"));
    turns.push(command("git commit -qm mine"));
    turns.push(FakeTurn::text("Done."));
    let d = Daemon::start_with(turns, developer_runs(&["git …"])).await;
    let dir = project();
    git(dir.path(), &["config", "user.name", "Bot"]);
    git(dir.path(), &["config", "user.email", "bot@example.com"]);
    git(dir.path(), &["branch", "yours"]);
    forge_testkit::write(dir.path(), "src/lib.rs", "stashed\n");
    git(dir.path(), &["stash", "-q"]);
    let refs = || {
        let all = git(dir.path(), &["for-each-ref"]);
        let all = all.lines().filter(|l| !l.contains("forge/"));
        all.map(String::from).collect::<Vec<_>>()
    };
    let was = refs();
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    let card = export(&client).await;
    ready(&client, &card).await;
    event(&mut notes, "run.completed", "run:1").await;
    let results = all_results(&d);
    for line in refused {
        let refused = results.iter().any(|r| {
            r.contains("nothing was run") && line.split(' ').take(2).all(|word| r.contains(word))
        });
        assert!(refused, "{line}: {results:#?}");
    }
    assert_eq!(refs(), was);
    assert_eq!(git(dir.path(), &["branch", "--show-current"]), "main");
    let commits = log(dir.path(), "forge/card-1");
    assert_eq!(commits, "mine\nchange src/lib.rs", "{results:#?}");
}

/// The file tools of a card's run reach its copy, and your checkout as
/// little as any other folder.
#[tokio::test(flavor = "multi_thread")]
async fn the_file_tools_in_a_copy_dont_reach_your_checkout() {
    let dir = project();
    let real = dir.path().canonicalize().expect("its real path");
    let lib = real.join("src/lib.rs").display().to_string();
    let turns = [
        writes(&lib, "taken\n"),
        FakeTurn::call("", "read_file", &json!({ "path": lib })),
        writes("../../../../../escaped.txt", "out\n"),
        FakeTurn::text("Done."),
    ];
    let d = Daemon::start_with(turns, may_write).await;
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    let card = export(&client).await;
    ready(&client, &card).await;
    event(&mut notes, "run.completed", "run:1").await;
    let results = all_results(&d);
    assert!(
        results.iter().all(|r| !r.contains("fn one")),
        "it read your file: {results:#?}"
    );
    assert_eq!(git(&real, &["status", "--porcelain"]), "");
    assert_eq!(log(&real, "forge/card-1"), "change src/lib.rs");
}

/// A program can move a copy off its branch where git's words don't show
/// it. Then nothing is committed, the card says so and doesn't ask whether
/// it's done, until the copy is back on its branch.
#[tokio::test(flavor = "multi_thread")]
async fn a_copy_that_left_its_branch_is_committed_nowhere() {
    let turns = [
        writes("src/csv.rs", "one\n"),
        command("./leave.sh"),
        FakeTurn::text("Exported."),
        command("./back.sh"),
        FakeTurn::text("It's back."),
    ];
    let d = Daemon::start_with(turns, developer_runs(&["./leave.sh", "./back.sh"])).await;
    let dir = project();
    program(dir.path(), "leave.sh", "git checkout -q -b other");
    program(dir.path(), "back.sh", "git checkout -q forge/card-1");
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    let card = export(&client).await;
    ready(&client, &card).await;
    event(&mut notes, "run.completed", "run:1").await;
    let why = "its copy isn't on forge/card-1 any more";
    let copy = copy_of(&client, 1).await;
    assert_eq!(copy.not_committed.as_deref(), Some(why));
    let told = crate::harness::history(&client, "#1").await;
    let told = told.last().expect("why");
    assert_eq!(told.text, format!("not committed: {why}"));
    let news = forge_proto::CardNews::NotCommitted { why: why.into() };
    assert_eq!(told.news, Some(news), "a client can set it apart");
    assert!(told.run_id.is_some(), "it's about the run");
    for branch in ["forge/card-1", "other"] {
        assert_eq!(log(dir.path(), branch).lines().count(), 3, "{branch}");
    }
    let asks = crate::harness::approvals(&client).await;
    assert_eq!(asks, [], "no \"done?\"");

    post(&client, "#1", "@developer go back to your branch").await;
    let asked = next_ask_of(&client, &mut notes, ApprovalKind::Done).await;
    assert_eq!(asked.run, Some(2));
    assert_eq!(copy_of(&client, 1).await.not_committed, None);
    on_the_branch(dir.path(), 1, "src/csv.rs").await;
}

/// What the run of card #1 came to in the project `dir`, as `setup` left
/// it: where it works, and what the card says last.
async fn began(dir: &Path, change: Option<Value>) -> (Option<CardWorks>, Vec<String>) {
    let d = Daemon::start([FakeTurn::text("Exported.")]).await;
    d.link(dir).await;
    let (client, mut notes) = d.watcher().await;
    if let Some(change) = change {
        let _: FolderInfo = call(&client, method::FOLDER_CHANGE, change).await;
    }
    let card = export(&client).await;
    ready(&client, &card).await;
    crate::harness::next_event(&mut notes, "the run's end", |e| {
        ["run.completed", "run.failed"].contains(&e.kind.as_str())
    })
    .await;
    (works(&client, 1).await, texts(&client, "#1").await)
}

/// Where a copy would lack files, or you want none, the card works in your
/// checkout and says why.
#[tokio::test(flavor = "multi_thread")]
async fn a_card_works_in_your_checkout_where_there_can_be_no_copy() {
    let empty = tempfile::tempdir().expect("a folder");
    git(empty.path(), &["init", "-q", "-b", "main"]);
    let larger = project();
    commit(larger.path(), "shop/src/lib.rs", "fn shop() {}\n");
    let lfs = project();
    let attributes = "*.psd filter=lfs diff=lfs merge=lfs -text\n";
    commit(lfs.path(), "assets/.gitattributes", attributes);
    let nested = project();
    let head = git(nested.path(), &["rev-parse", "HEAD"]);
    let entry = format!("160000,{head},vendor");
    git(
        nested.path(),
        &["update-index", "--add", "--cacheinfo", &entry],
    );
    git(nested.path(), &["commit", "-qm", "vendor"]);
    let no_git = tempfile::tempdir().expect("a folder");
    let off = project();
    for (dir, change, says) in [
        (empty.path().to_path_buf(), None, "it has no commit yet"),
        (
            larger.path().join("shop"),
            None,
            "it isn't the top of a Git repository",
        ),
        (
            no_git.path().to_path_buf(),
            None,
            "it isn't the top of a Git repository",
        ),
        (lfs.path().to_path_buf(), None, "it uses Git LFS"),
        (nested.path().to_path_buf(), None, "it uses submodules"),
        (
            off.path().to_path_buf(),
            Some(json!({ "name": "app", "copies": false })),
            "copies are off for app",
        ),
    ] {
        let (works, told) = began(&dir, change).await;
        let folder = dir.canonicalize().expect("a path").display().to_string();
        let expected = CardWorks::Checkout {
            folder,
            why: says.into(),
        };
        assert_eq!(works, Some(expected));
        assert_eq!(told.last().map(String::as_str), Some("Exported."), "{says}");
    }
}

/// The card's branch would have the name of one of yours: it doesn't start,
/// and says why.
#[tokio::test(flavor = "multi_thread")]
async fn a_card_doesnt_start_on_a_branch_of_yours() {
    let taken = project();
    git(taken.path(), &["branch", "forge/card-1"]);
    let (_, told) = began(taken.path(), None).await;
    let last = told.last().expect("why");
    assert!(last.starts_with("run #1 failed: "), "{last}");
    let says = "has a branch `forge/card-1` that Forge didn't make";
    assert!(last.contains(says), "{last}");
    let listed = git(taken.path(), &["worktree", "list"]);
    assert_eq!(listed.lines().count(), 1, "{listed}");
}

/// Your checkout is on no branch: the card stays in Ready, says why, and
/// starts by itself once there's a branch to begin at.
#[tokio::test(flavor = "multi_thread")]
async fn a_card_starts_once_your_checkout_is_on_a_branch() {
    let turns = [writes("src/csv.rs", "one\n"), FakeTurn::text("Exported.")];
    let d = Daemon::start_with(turns, may_write).await;
    let dir = project();
    git(dir.path(), &["checkout", "-q", "--detach"]);
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    let card = export(&client).await;
    ready(&client, &card).await;
    let held = crate::move_cards::card(&client, 1).await;
    let folder = dir.path().canonicalize().expect("its real path");
    let folder = folder.display().to_string();
    assert_eq!(held.column, CardColumn::Ready);
    assert_eq!(held.on_no_branch.as_deref(), Some(&*folder));
    let says =
        format!("card #1 can't start: {folder} is on no branch. It starts once it's on one.");
    let told = texts(&client, &held.project).await;
    assert_eq!(told.iter().filter(|text| **text == says).count(), 1);
    assert_eq!(crate::harness::runs(&client).await.len(), 0);

    git(dir.path(), &["checkout", "-q", "-b", "fix"]);
    event(&mut notes, "run.completed", "run:1").await;
    let begun = crate::move_cards::card(&client, 1).await;
    assert_eq!(begun.on_no_branch, None);
    assert_eq!(copy_of(&client, 1).await.onto, "fix");
}

/// A bot's move doesn't have a card wait for a branch: what it starts later
/// wouldn't be in its run's chain (ADR 15).
#[tokio::test(flavor = "multi_thread")]
async fn a_bot_starts_no_card_from_no_branch() {
    let turns = [
        crate::move_cards::moving(1, "ready"),
        FakeTurn::text("It can't start."),
    ];
    let rules = crate::move_cards::lead("ready_card = \"always\"");
    let d = Daemon::start_with(turns, rules).await;
    let dir = project();
    git(dir.path(), &["checkout", "-q", "--detach"]);
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    export(&client).await;
    post(&client, "all", "@lead start #1").await;
    event(&mut notes, "run.completed", "run:1").await;
    let results = all_results(&d);
    assert!(results[0].contains("is on no branch"), "{results:?}");
    let card = crate::move_cards::card(&client, 1).await;
    assert_eq!(
        (card.column, card.on_no_branch),
        (CardColumn::Backlog, None)
    );
}

/// Only what Git ignores comes along, from inside the folder, and never on
/// the card's branch. What can't be is refused as you name it.
#[tokio::test(flavor = "multi_thread")]
async fn a_copy_has_what_you_have_it_bring() {
    let d = Daemon::start([FakeTurn::text("Exported.")]).await;
    let dir = project();
    commit(dir.path(), ".gitignore", ".env\ndeps/\nout\n");
    forge_testkit::write(dir.path(), ".env", "KEY=1\n");
    forge_testkit::write(dir.path(), "deps/a/index.js", "a\n");
    let outside = tempfile::tempdir().expect("a folder");
    std::os::unix::fs::symlink(outside.path(), dir.path().join("out")).expect("a link");
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    for name in ["../x", "out", "src/lib.rs", "nowhere"] {
        let params = json!({ "name": "app", "bring": [".env", name] });
        let (refused, why) = refusal(&client, method::FOLDER_CHANGE, params).await;
        assert_eq!(refused, code::INVALID_PARAMS, "{why}");
        assert!(why.contains(name), "{why}");
    }
    let bring = json!({ "name": "app", "bring": [".env", "deps"] });
    let changed: FolderInfo = call(&client, method::FOLDER_CHANGE, bring).await;
    assert_eq!((changed.copies, changed.bring.len()), (true, 2));
    std::fs::remove_file(dir.path().join(".env")).expect("gone since");

    let card = export(&client).await;
    ready(&client, &card).await;
    event(&mut notes, "run.completed", "run:1").await;
    let at = folder_of(&client, 1).await;
    assert!(at.join("deps/a/index.js").exists());
    let told = texts(&client, "#1").await;
    let says = "`.env` isn't in it: it isn't there";
    assert!(told.iter().any(|text| text.contains(says)), "{told:?}");
    let files = git(
        dir.path(),
        &["ls-tree", "-r", "--name-only", "forge/card-1"],
    );
    assert_eq!(files, ".gitignore\nsrc/lib.rs");
}

/// A check is a command as a bot writes one: what Forge couldn't run is
/// refused as you name it, and nothing changes then.
#[tokio::test(flavor = "multi_thread")]
async fn a_check_that_couldnt_run_is_refused_as_you_name_it() {
    let d = Daemon::start([]).await;
    let dir = project();
    d.link(dir.path()).await;
    let (client, _notes) = d.watcher().await;
    let checks = async |checks: &[&str]| {
        let params = json!({ "name": "app", "checks": checks });
        let changed: FolderInfo = call(&client, method::FOLDER_CHANGE, params).await;
        changed.checks
    };
    let two = ["cargo test && cargo fmt --check", "npm test"];
    assert_eq!(checks(&two).await, two);
    for unrunnable in ["", "echo $HOME", "CI=1 cargo test"] {
        let params = json!({ "name": "app", "checks": ["true", unrunnable] });
        let (refused, why) = refusal(&client, method::FOLDER_CHANGE, params).await;
        assert_eq!(refused, code::INVALID_PARAMS, "{why}");
    }
    let bring = json!({ "name": "app", "bring": [] });
    let kept: FolderInfo = call(&client, method::FOLDER_CHANGE, bring).await;
    assert_eq!(kept.checks, two);
    assert_eq!(checks(&[]).await, [""; 0]);
}

/// A bot that a card's run asks reads the card's copy, where the work it's
/// asked about is.
#[tokio::test(flavor = "multi_thread")]
async fn a_question_from_a_cards_run_is_answered_in_the_cards_copy() {
    let question = json!({ "bot": "qa", "question": "Is csv.rs right?" });
    let turns = [
        writes("src/csv.rs", "right\n"),
        FakeTurn::call("", "ask_bot", &question),
        FakeTurn::call("", "read_file", &json!({ "path": "src/csv.rs" })),
        FakeTurn::text("It is."),
        FakeTurn::text("Exported."),
        FakeTurn::text("It still is."),
    ];
    let d = Daemon::start_with(turns, |f| {
        may_write(f);
        qa_bot(f);
        crate::harness::file_permissions(f, "qa", "read = \"always\"");
    })
    .await;
    let dir = project();
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    let card = export(&client).await;
    ready(&client, &card).await;
    event(&mut notes, "run.completed", "run:1").await;
    let results = all_results(&d);
    assert!(results.iter().any(|r| r.contains("right")), "{results:#?}");
    let at = folder_of(&client, 1).await.display().to_string();
    let asked = run_detail(&client, 2).await;
    assert_eq!(asked.workspace.as_ref(), Some(&at));

    // So does one you ask on the card, which isn't the card's own run.
    post(&client, "#1", "@qa is csv.rs right?").await;
    event(&mut notes, "run.completed", "run:3").await;
    let asked = run_detail(&client, 3).await;
    assert_eq!((asked.run.bot.as_str(), asked.workspace), ("qa", Some(at)));
}

/// A workflow on a card works in the copy the card has, and a run you start
/// on the card after it goes on there: one branch has the work of both.
#[tokio::test(flavor = "multi_thread")]
async fn a_workflow_on_a_card_and_its_runs_share_the_cards_copy() {
    let steps = "input = \"card\"\nworkspace = \"branch\"\n\n[[step]]\nkey = \"build\"\n\
                 kind = \"bot\"\nbot = \"developer\"\n";
    let question = json!({ "bot": "qa", "question": "Is csv.rs right?" });
    let turns = [
        writes("src/csv.rs", "right\n"),
        FakeTurn::call("", "ask_bot", &question),
        FakeTurn::call("", "read_file", &json!({ "path": "src/csv.rs" })),
        FakeTurn::text("It is."),
        FakeTurn::text("Built."),
        writes("src/header.rs", "header\n"),
        FakeTurn::text("With a header."),
    ];
    let d = Daemon::start_with(turns, |f| {
        may_write(f);
        qa_bot(f);
        crate::harness::file_permissions(f, "qa", "read = \"always\"");
        crate::workflows::workflow(f, "feature", steps);
    })
    .await;
    let dir = project();
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    let card = export(&client).await;
    ready(&client, &card).await;
    let done = forge_proto::WorkflowStatus::Completed;
    let done = crate::workflows::until(&client, 1, done).await;
    assert_eq!(done.branch.as_deref(), Some("forge/card-1"));
    let at = folder_of(&client, 1).await;
    on_the_branch(dir.path(), 1, "src/csv.rs").await;

    post(&client, "#1", "@developer it needs a header").await;
    event(&mut notes, "run.completed", "run:3").await;
    let files = on_the_branch(dir.path(), 1, "src/header.rs").await;
    assert_eq!(files, "src/csv.rs\nsrc/header.rs\nsrc/lib.rs");
    for run in 1..=3 {
        let works = run_detail(&client, run).await.workspace;
        assert_eq!(works, Some(at.display().to_string()), "run #{run}");
    }
    assert_eq!(git(dir.path(), &["status", "--porcelain"]), "");
}

/// A small job in a copy with the real `cargo` and `npm`, by a bot in the
/// sandbox and by one that isn't. For a Mac that has both (`cargo test -p
/// forged --test scenarios -- --ignored --nocapture small_job`, which prints
/// what each command said).
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs cargo and npm installed"]
async fn a_small_job_with_cargo_and_npm_works_in_a_copy() {
    let lines = [
        "cargo test --offline",
        "npm test",
        "cargo build --offline",
        "git status --short",
        "git add src/lib.rs",
    ];
    for sandbox in ["always", "never"] {
        let mut turns = vec![writes("src/added.rs", "pub fn two() -> u8 {\n    2\n}\n")];
        turns.extend(lines.iter().map(|line| command(line)));
        turns.push(FakeTurn::text("Done."));
        let mut d = Daemon::start_with(turns, |f| {
            developer_runs(&["cargo …", "npm …", "git …"])(f);
            let bot = f.join("bots/developer/bot.toml");
            let text = std::fs::read_to_string(&bot).expect("bot.toml");
            let boxed = format!("[permissions]\nsandbox = \"{sandbox}\"");
            std::fs::write(bot, text.replace("[permissions]", &boxed)).expect("written");
        })
        .await;
        d.programs = cargo_and_npm();
        d.restart().await;
        let dir = project();
        for (path, text) in [
            (
                "Cargo.toml",
                "[package]\nname = \"job\"\nedition = \"2024\"\n",
            ),
            (
                "src/lib.rs",
                "mod added;\n#[test]\nfn adds() {\n    assert_eq!(added::two(), 2);\n}\n",
            ),
            (".gitignore", "target/\nnode_modules/\nCargo.lock\n"),
            (
                "package.json",
                "{\"name\":\"job\",\"scripts\":{\"test\":\"node test.js\"}}\n",
            ),
            ("test.js", "console.log('dep says ' + require('dep'));\n"),
        ] {
            commit(dir.path(), path, text);
        }
        let dep = "module.exports = 'hello';\n";
        forge_testkit::write(dir.path(), "node_modules/dep/index.js", dep);
        d.link(dir.path()).await;
        let (client, mut notes) = d.watcher().await;
        let bring = json!({ "name": "app", "bring": ["node_modules"] });
        let _: FolderInfo = call(&client, method::FOLDER_CHANGE, bring).await;
        let card = export(&client).await;
        ready(&client, &card).await;
        event(&mut notes, "run.completed", "run:1").await;
        let results = all_results(&d);
        eprintln!("sandbox = {sandbox}: {results:#?}");
        let ran = |line: &str, said: &str| {
            let mut all = results.iter();
            all.any(|r| r.contains(line) && r.contains(said) && r.contains("[exit code 0]"))
        };
        assert!(ran("cargo test", "1 passed"), "{sandbox}");
        assert!(ran("npm test", "dep says hello"), "{sandbox}");
        on_the_branch(dir.path(), 1, "src/added.rs").await;
        assert_eq!(git(dir.path(), &["status", "--porcelain"]), "");
    }
}

/// The folder your own `npm` is in, and the one of the Rust toolchain
/// itself: rustup would look for it in the tests' home.
fn cargo_and_npm() -> Vec<PathBuf> {
    let said = |program: &str, args: &[&str]| {
        let done = std::process::Command::new(program).args(args).output();
        let done = done.unwrap_or_else(|e| panic!("{program}: {e}"));
        PathBuf::from(String::from_utf8_lossy(&done.stdout).trim())
    };
    let npm = said("/usr/bin/which", &["npm"]);
    let npm = npm.parent().expect("npm is installed").to_path_buf();
    vec![npm, said("rustc", &["--print", "sysroot"]).join("bin")]
}

/// Work that can't be committed is lost nowhere: here Git can't write it,
/// as on a full disk. The copy stays, though its card is done, until it
/// can be.
#[tokio::test(flavor = "multi_thread")]
async fn work_that_cant_be_committed_stays_in_the_copy() {
    use std::os::unix::fs::PermissionsExt;
    let turns = [
        writes("src/csv.rs", "one\n"),
        command("true"),
        FakeTurn::text("Exported."),
    ];
    let d = Daemon::start_with(turns, may_write).await;
    let dir = project();
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    let card = export(&client).await;
    ready(&client, &card).await;
    let ask = next_ask(&mut notes).await;
    let objects = dir.path().join(".git/objects");
    let folders = std::fs::read_dir(&objects).expect("the objects");
    let mut folders: Vec<PathBuf> = folders.flatten().map(|entry| entry.path()).collect();
    folders.push(objects);
    let mode = |mode| {
        for folder in &folders {
            let mode = std::fs::Permissions::from_mode(mode);
            std::fs::set_permissions(folder, mode).expect("its mode");
        }
    };
    mode(0o500);
    let no = resolve(&client, ask, GrantScope::Deny, None).await;
    no.expect("taken");
    event(&mut notes, "run.completed", "run:1").await;
    let copy = copy_of(&client, 1).await;
    assert!(copy.not_committed.is_some(), "{copy:?}");
    let told = texts(&client, "#1").await;
    let last = told.last().expect("why");
    assert!(last.starts_with("not committed: "), "{last}");

    // Done all the same: the look and the sweep leave the copy.
    let card: CardInfo = crate::move_cards::card(&client, 1).await;
    let to = json!({ "number": 1, "version": card.version, "column": "done" });
    let _: CardInfo = call(&client, method::CARD_MOVE, to).await;
    swept(&d, 1).await;
    let at = folder_of(&client, 1).await;
    assert!(at.join("src/csv.rs").exists());

    mode(0o700);
    swept(&d, 1).await;
    assert_eq!(copy_of(&client, 1).await.folder, None);
    let files = on_the_branch(dir.path(), 1, "src/csv.rs").await;
    assert_eq!(files, "src/csv.rs\nsrc/lib.rs");
}
