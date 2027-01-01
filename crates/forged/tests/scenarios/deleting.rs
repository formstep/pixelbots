//! A project you delete (spec §4.4, ADR 71) goes with all that's its, and
//! nothing else does: not its folder, its branches, nor another project's.
//! What's in the way of it is said and stays. A forged killed in the middle
//! is in `survives_kill/deleting.rs`; which rows go is decided in
//! forge-store's `projects/deleting.rs`.

use crate::copies::{folder_of, log, on_the_branch};
use crate::harness::{
    Daemon, MAIN, call, command, event, events, eventually, git, history, may_write, next_ask,
    next_ask_of, post, projects, refusal, resolve, rpc, run_detail, works_in, writes,
};
use crate::routines::{commit, project};
use forge::Client;
use forge_llm::FakeTurn;
use forge_proto::{
    ApprovalKind, CardColumn, CardInfo, GrantScope, ProjectDeletion, ProjectInfo, code, method,
};
use serde_json::{Value, json};
use std::path::Path;
use std::time::Duration;

/// The project `zoo` with developer in it, which works in `app`, and its
/// card "Count the zebras" in Backlog.
async fn zoo(client: &Client) -> CardInfo {
    let new = json!({ "name": "zoo", "about": "Every zebra.", "bots": ["developer"] });
    let _: ProjectInfo = call(client, method::PROJECT_NEW, new).await;
    works_in(client, "zoo", "app").await;
    let card = json!({
        "title": "Count the zebras", "project": "zoo", "assignee": { "bot": "developer" },
    });
    call(client, method::CARD_CREATE, card).await
}

async fn moved(client: &Client, number: u64, column: &str) -> CardInfo {
    let version = crate::move_cards::card(client, number).await.version;
    let to = json!({ "number": number, "version": version, "column": column });
    call(client, method::CARD_MOVE, to).await
}

/// Whether `word` is in a file in `folder` or below, or in one's name.
fn on_disk(folder: &Path, word: &str) -> bool {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return false; // gone meanwhile
    };
    entries.flatten().any(|entry| {
        let path = entry.path();
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            return on_disk(&path, word);
        }
        let bytes = std::fs::read(&path).unwrap_or_default();
        bytes.windows(word.len()).any(|at| at == word.as_bytes())
    })
}

/// Its cards, chat and runs' words are nowhere in Forge's data any more, the
/// copies of the database among it; its branch has all the work, also what
/// wasn't committed yet, and the folder and the main project are as they
/// were.
#[tokio::test(flavor = "multi_thread")]
async fn a_deleted_project_is_gone_and_its_folder_and_branches_arent() {
    let turns = [
        writes("src/zoo.rs", "zebra\n"),
        FakeTurn::text("One zebra."),
        FakeTurn::text("Two of them."),
    ];
    let d = Daemon::start_with(turns, may_write).await;
    let dir = project();
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    // Before anything's there that the lead would report meanwhile.
    d.clock.sleep(Duration::from_secs(2 * 3600));
    let stays = json!({ "title": "Feed the lions" });
    let stays: CardInfo = call(&client, method::CARD_CREATE, stays).await;
    let card = zoo(&client).await.number;
    moved(&client, card, "ready").await;
    next_ask_of(&client, &mut notes, ApprovalKind::Done).await;
    on_the_branch(dir.path(), card, "src/zoo.rs").await;
    let copy = folder_of(&client, card).await;
    forge_testkit::write(&copy, "yours.txt", "a zebra\n");
    let asked = post(&client, "zoo", "@developer how many zebras?")
        .await
        .runs[0]
        .number;
    event(&mut notes, "run.completed", &format!("run:{asked}")).await;
    let runs = [1, asked];
    let mut sessions = Vec::new();
    for run in runs {
        sessions.push(d.session_dir(&run_detail(&client, run).await.run.id));
    }
    assert!(sessions.iter().all(|session| session.is_dir()));

    // Out of Review it's asked about no more.
    let zoo = json!({ "name": "zoo" });
    let (code, why) = refusal(&client, method::PROJECT_DELETE, zoo.clone()).await;
    assert_eq!(code, code::CONFLICT);
    assert!(why.contains("waits for your answer: give it first; `pixelbots approval show"));
    moved(&client, card, "backlog").await;

    let backups = d.factory_data().join("backups");
    eventually("the day's copy", async || {
        std::fs::read_dir(&backups)
            .is_ok_and(|mut f| f.next().is_some())
            .then_some(())
    })
    .await;
    std::fs::write(backups.join("before-schema-7.db"), "a zebra").expect("an older copy");
    let status = git(dir.path(), &["status", "--porcelain"]);
    let main = log(dir.path(), "main");

    let expected = ProjectDeletion {
        name: "zoo".into(),
        cards: 1,
        open: 0,
        files: 0,
    };
    let would: ProjectDeletion = call(&client, method::PROJECT_DELETION, zoo.clone()).await;
    assert_eq!(would, expected);
    assert_eq!(projects(&client).await.len(), 2, "asking deletes nothing");
    let went: ProjectDeletion = call(&client, method::PROJECT_DELETE, zoo.clone()).await;
    assert_eq!(went, expected);
    let told = event(&mut notes, "project.deleted", "factory").await;
    assert_eq!(told.data, json!({ "project": "zoo" }));

    // At once, for whoever asks forged.
    let names: Vec<_> = projects(&client)
        .await
        .into_iter()
        .map(|p| p.name)
        .collect();
    assert_eq!(names, [MAIN]);
    for (method, params) in [
        (method::PROJECT_DELETE, zoo),
        (method::CARD_SHOW, json!({ "number": card })),
        (method::BOARD_SHOW, json!({ "project": "zoo" })),
    ] {
        let (code, why) = refusal(&client, method, params).await;
        assert_eq!(code, code::NOT_FOUND, "{method}: {why}");
    }
    let log_now = events(&client).await;
    assert!(!log_now.iter().any(|e| e.data.to_string().contains("zebra")));
    // A run says that it was, and what it used.
    let run = run_detail(&client, asked).await;
    assert_eq!((run.steps.len(), run.said), (0, None));
    assert!(run.run.tokens_out > 0);

    // And from the disk soon after.
    let data = d.home.path();
    eventually("nothing of it is left", async || {
        let left =
            on_disk(&data.join("factories"), "zebra") || on_disk(&data.join("sessions"), "zebra");
        (!left).then_some(())
    })
    .await;
    assert!(!copy.exists() && !sessions.iter().any(|session| session.exists()));
    let copies = std::fs::read_dir(&backups).expect("the copies");
    assert_eq!(copies.count(), 1, "one, made since");

    let branch = format!("forge/card-{card}");
    let files = git(dir.path(), &["ls-tree", "-r", "--name-only", &branch]);
    assert_eq!(files, "src/lib.rs\nsrc/zoo.rs\nyours.txt");
    assert_eq!(git(dir.path(), &["status", "--porcelain"]), status);
    assert_eq!(log(dir.path(), "main"), main);
    let listed = git(dir.path(), &["worktree", "list"]);
    assert_eq!(listed.lines().count(), 1, "{listed}");
    let still = crate::move_cards::card(&client, stays.number).await;
    assert_eq!(still, stays);
}

/// Work that Git can't commit is lost by no delete: here a merge in the
/// card's copy isn't finished. Asking says so once it's known, and no longer
/// than it's so.
#[tokio::test(flavor = "multi_thread")]
async fn a_project_whose_card_has_work_that_cant_be_committed_isnt_deleted() {
    let turns = [
        writes("src/zoo.rs", "zebra\n"),
        FakeTurn::text("One."),
        command("git merge --abort"),
        FakeTurn::text("The merge is given up."),
    ];
    let d = Daemon::start_with(turns, may_write).await;
    let dir = project();
    git(dir.path(), &["config", "user.name", "You"]);
    git(dir.path(), &["config", "user.email", "you@example.com"]);
    git(dir.path(), &["checkout", "-q", "-b", "yours"]);
    commit(dir.path(), "src/yours.rs", "fn yours() {}\n");
    git(dir.path(), &["checkout", "-q", "main"]);
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    let card = zoo(&client).await.number;
    moved(&client, card, "ready").await;
    next_ask_of(&client, &mut notes, ApprovalKind::Done).await;
    moved(&client, card, "backlog").await;
    let copy = folder_of(&client, card).await;
    git(&copy, &["merge", "--no-ff", "--no-commit", "yours"]);

    // Nobody has looked at the copy since.
    let zoo = json!({ "name": "zoo" });
    let _: ProjectDeletion = call(&client, method::PROJECT_DELETION, zoo.clone()).await;
    for method in [method::PROJECT_DELETE, method::PROJECT_DELETION] {
        let refused: Result<Value, _> = client.call(method, zoo.clone()).await;
        let refused = rpc(refused.expect_err(method));
        assert_eq!(refused.code, code::CONFLICT, "{method}");
        assert_eq!(
            refused.message,
            format!(
                "`zoo` can't be deleted yet: card #{card} has work that can't be committed, and \
                 it would be lost: `pixelbots card show {card}` says why and where it is; commit it \
                 there first, or remove that folder"
            )
        );
        let data = json!({ "in_the_way": "uncommitted", "card": card });
        assert_eq!(refused.data, Some(data), "{method}");
    }
    assert!(copy.join("src/yours.rs").exists(), "it's all still there");
    let told = history(&client, &format!("#{card}")).await;
    let why = "not committed: a merge in its copy isn't finished";
    let times = told.iter().filter(|said| said.text == why).count();
    assert_eq!(times, 1, "the card says why, once");

    // As the Mac app says: its bot puts that right, asked on the card, once
    // you let it run the command.
    post(&client, &format!("#{card}"), "@developer put that right").await;
    let ask = next_ask(&mut notes).await;
    let yes = resolve(&client, ask, GrantScope::Once, None).await;
    yes.expect("taken");
    next_ask_of(&client, &mut notes, ApprovalKind::Done).await;
    moved(&client, card, "backlog").await;
    assert!(!copy.join("src/yours.rs").exists(), "the merge is given up");
    for method in [method::PROJECT_DELETION, method::PROJECT_DELETE] {
        let _: ProjectDeletion = call(&client, method, zoo.clone()).await;
    }
    on_the_branch(dir.path(), card, "src/zoo.rs").await;
}

/// Nothing is stopped by a delete: what's in the way is said, with what ends
/// it, and all of it stays.
#[tokio::test(flavor = "multi_thread")]
async fn a_project_that_something_works_in_isnt_deleted_nor_is_the_main_one() {
    let turns = [command("true"), FakeTurn::text("Counted.")];
    let mut d = Daemon::start(turns).await;
    let _dir = d.new_project(&[]).await;
    let (client, mut notes) = d.watcher().await;
    let card = zoo(&client).await.number;
    post(&client, "zoo", "@developer count").await;
    let ask = next_ask(&mut notes).await;
    let refused = async |name: &str, says: &str, data: Value| {
        for method in [method::PROJECT_DELETION, method::PROJECT_DELETE] {
            let refused: Result<Value, _> = client.call(method, json!({ "name": name })).await;
            let refused = rpc(refused.expect_err(method));
            assert_eq!(
                (refused.code, refused.message.as_str()),
                (code::CONFLICT, says)
            );
            assert_eq!(
                refused.data.as_ref(),
                Some(&data),
                "{method}, for an app's own words"
            );
        }
    };
    refused(
        "zoo",
        "`zoo` can't be deleted yet: run #1 (waiting) still works in it: let it end first, or \
         end it with `pixelbots run cancel 1`",
        json!({ "in_the_way": "run", "number": 1 }),
    )
    .await;
    refused(
        MAIN,
        "`test-factory` is the main project, which takes the work that names no other, so it \
         can't be deleted",
        json!({ "in_the_way": "main" }),
    )
    .await;
    for method in [method::PROJECT_DELETION, method::PROJECT_DELETE] {
        let (code, why) = refusal(&client, method, json!({ "name": "nope" })).await;
        assert_eq!(code, code::NOT_FOUND, "{why}");
    }
    let still = crate::move_cards::card(&client, card).await;
    assert_eq!(still.column, CardColumn::Backlog);
    assert_eq!(history(&client, "zoo").await.len(), 2, "yours, and the ask");

    // Once it has ended, nothing is in the way.
    let yes = resolve(&client, ask, GrantScope::Once, None).await;
    yes.expect("taken");
    event(&mut notes, "run.completed", "run:1").await;
    let _: ProjectDeletion = call(&client, method::PROJECT_DELETE, json!({ "name": "zoo" })).await;

    // One of its name begins anew, after a restart too.
    let new = json!({ "name": "zoo", "bots": ["developer"] });
    let anew: ProjectInfo = call(&client, method::PROJECT_NEW, new).await;
    assert_eq!((anew.open, anew.about.as_str()), (0, ""));
    drop((client, notes));
    d.restart().await;
    let client = d.client().await;
    assert!(history(&client, "zoo").await.is_empty());
    let next = json!({ "title": "Anew", "project": "zoo" });
    let next: CardInfo = call(&client, method::CARD_CREATE, next).await;
    assert!(next.number > card, "a number is given once");
    let _: Value = call(&client, method::PROJECT_DELETE, json!({ "name": "zoo" })).await;
}
