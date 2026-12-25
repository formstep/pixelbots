//! What goes wrong as a card's work comes in (spec §10.1), row by row as
//! docs/design/card-copies.md has it, with real repositories: nothing of
//! yours has changed then, the card says why, and its bot mends it once or
//! you're asked.

use crate::arriving::{Shop, done_ask, way};
use crate::card_work::FEATURE;
use crate::copies::{copy_of, folder_of, program};
use crate::harness::{
    all_results, approval, approvals, asked_with, eventually, git, link_folder, not_done, reload,
    resolve, runs, writes,
};
use crate::move_cards::card;
use crate::routines::{commit, project};
use crate::workflows::workflow;
use forge_llm::FakeTurn;
use forge_proto::{Ask, CardColumn, DoneChanged, GrantScope, NotInWhy};
use serde_json::json;

/// developer writes `src/lib.rs` as `text`, which it has read.
fn rewrites(text: &str) -> [FakeTurn; 2] {
    [
        FakeTurn::call("", "read_file", &json!({ "path": "src/lib.rs" })),
        writes("src/lib.rs", text),
    ]
}

/// The turns of a run that writes `src/lib.rs` and says `said`.
fn changes(text: &str, said: &str) -> Vec<FakeTurn> {
    let mut turns = rewrites(text).to_vec();
    turns.push(FakeTurn::text(said));
    turns
}

fn nothing_changed(shop: &Shop, main: &str) {
    assert_eq!(shop.main(), main);
    assert_eq!(shop.status(), "");
}

/// You and the card changed the same line: its bot finds both sides marked
/// in its copy and solves it, Forge commits the merge, and you're asked
/// again with what's new. The commit you agree to then comes in.
#[tokio::test(flavor = "multi_thread")]
async fn a_conflict_goes_to_the_bot_and_then_to_you() {
    let mut turns = changes("fn card() {}\n", "Renamed.");
    turns.extend(changes("fn both() {}\n", "Both."));
    let mut shop = Shop::new(turns).await;
    let asked = shop.finished().await;
    let main = commit(shop.at(), "src/lib.rs", "fn yours() {}\n");
    shop.yes(&asked).await;
    let not = shop.not_in(1, 0).await;
    let files = vec!["src/lib.rs".to_string()];
    assert_eq!(not.why, NotInWhy::Conflicts { files });
    assert!(!not.again);
    nothing_changed(&shop, &main);

    let asked = shop.asks().await;
    let told = asked_with(&shop.d, "it conflicts with the branch it goes back to");
    assert!(
        told.iter().any(|text| text.contains("src/lib.rs")),
        "{told:?}"
    );
    let marked = all_results(&shop.d);
    let marked = marked
        .iter()
        .any(|r| r.contains("<<<<<<<") && r.contains("fn yours"));
    assert!(marked, "both sides are in its file");
    assert_eq!(asked.run, Some(2));
    let done = done_ask(&asked);
    assert!(
        done.agreed_at_ms.is_some() && done.missed.is_none(),
        "{done:?}"
    );
    let new = &done.branch.as_ref().expect("a branch").new;
    assert_eq!(new[0].path, "src/lib.rs");
    let parents = git(shop.at(), &["log", "-1", "--format=%P", "forge/card-1"]);
    assert_eq!(parents.split(' ').nth(1), Some(main.as_str()), "a merge");
    nothing_changed(&shop, &main);

    shop.yes(&asked).await;
    eventually("it's in", async || {
        (card(&shop.client, 1).await.column == CardColumn::Done).then_some(())
    })
    .await;
    let text = std::fs::read_to_string(shop.at().join("src/lib.rs"));
    assert_eq!(text.expect("the file"), "fn both() {}\n");
    assert_eq!(shop.status(), "");
}

/// A bot that leaves the marks has solved nothing: they're committed
/// nowhere, and there's no "done?".
#[tokio::test(flavor = "multi_thread")]
async fn marks_left_in_a_file_are_never_committed() {
    let mut turns = changes("fn card() {}\n", "Renamed.");
    turns.push(FakeTurn::text("Looks fine."));
    let mut shop = Shop::new(turns).await;
    let asked = shop.finished().await;
    commit(shop.at(), "src/lib.rs", "fn yours() {}\n");
    let tip = git(shop.at(), &["rev-parse", "forge/card-1"]);
    shop.yes(&asked).await;
    let why = eventually("the card says why", async || {
        copy_of(&shop.client, 1).await.not_committed
    })
    .await;
    assert_eq!(why, "both sides are still marked in src/lib.rs");
    assert_eq!(git(shop.at(), &["rev-parse", "forge/card-1"]), tip);
    assert_eq!(approvals(&shop.client).await, []);
}

/// Marks that Forge can't look for, in a file it can't read or one that's
/// too long, are never committed either, and the card says which it is.
#[tokio::test(flavor = "multi_thread")]
async fn a_file_forge_cant_look_through_is_never_committed() {
    for (does, why) in [
        ("chmod 000 src/lib.rs", "can't be read (permission denied)"),
        (
            "{ head -c 17000000 /dev/zero | tr '\\0' x; echo; cat src/lib.rs; } > long && \
             mv long src/lib.rs",
            "is longer than 16 MiB",
        ),
    ] {
        let mut turns = changes("fn card() {}\n", "Renamed.");
        turns.extend([
            crate::harness::command("./solve.sh"),
            FakeTurn::text("Solved."),
        ]);
        let mut shop = Shop::new(turns).await;
        program(shop.at(), "solve.sh", does);
        let asked = shop.finished().await;
        commit(shop.at(), "src/lib.rs", "fn yours() {}\n");
        let tip = git(shop.at(), &["rev-parse", "forge/card-1"]);
        shop.yes(&asked).await;
        let said = eventually("the card says why", async || {
            copy_of(&shop.client, 1).await.not_committed
        })
        .await;
        let says = format!("src/lib.rs {why}, so Forge can't tell whether it's solved");
        assert_eq!(said, says);
        assert_eq!(git(shop.at(), &["rev-parse", "forge/card-1"]), tip);
        assert_eq!(approvals(&shop.client).await, [], "there's no \"done?\"");
    }
}

/// A check that fails goes to the bot once, with what it printed. The same
/// check again waits for you, and your words begin the count anew.
#[tokio::test(flavor = "multi_thread")]
async fn a_failed_check_goes_to_the_bot_once_and_then_to_you() {
    let mut shop = Shop::new([
        writes("src/csv.rs", "bad\n"),
        FakeTurn::text("Exported."),
        writes("src/one.rs", "1\n"),
        FakeTurn::text("Better."),
        writes("src/two.rs", "2\n"),
        FakeTurn::text("Better still."),
        writes("src/three.rs", "3\n"),
        FakeTurn::text("There."),
    ])
    .await;
    program(
        shop.at(),
        "check.sh",
        "echo found $(cat src/csv.rs)\nexit 3",
    );
    shop.checks(&["true", "./check.sh", "touch never"]).await;
    let asked = shop.finished().await;
    let main = shop.main();
    shop.yes(&asked).await;
    let not = shop.not_in(1, 0).await;
    let NotInWhy::Check {
        command,
        ran_out_ms: None,
        printed,
    } = &not.why
    else {
        panic!("{:?}", not.why);
    };
    assert_eq!(
        (&**command, printed.trim(), not.again),
        ("./check.sh", "found bad", false)
    );

    let asked = shop.asks().await;
    assert_eq!(asked.run, Some(2), "its bot worked on by itself");
    let told = asked_with(&shop.d, "`./check.sh` failed");
    assert!(
        told.iter().any(|text| text.contains("found bad")),
        "{told:?}"
    );
    shop.yes(&asked).await;
    let not = shop.not_in(1, 1).await;
    assert!(not.again);
    let asked = shop.asks().await;
    let missed = done_ask(&asked).missed.as_ref().expect("why you're asked");
    assert!(missed.again);
    assert_eq!(runs(&shop.client).await.len(), 2, "no third try");
    let at = folder_of(&shop.client, 1).await;
    assert_eq!(git(&at, &["status", "--porcelain"]), "", "it's put back");
    nothing_changed(&shop, &main);

    let no = not_done(&shop.client, asked.id, "look at the file").await;
    no.expect("taken");
    let asked = shop.asks().await;
    assert_eq!(done_ask(&asked).missed, None);
    shop.yes(&asked).await;
    let not = shop.not_in(1, 2).await;
    assert!(!not.again, "your words begin it anew");
    assert_eq!(shop.asks().await.run, Some(4));
    nothing_changed(&shop, &main);
}

/// Your own file is in the way: it's named before you answer, a yes brings
/// nothing in and starts no bot, and once you've put it away it comes in.
#[tokio::test(flavor = "multi_thread")]
async fn a_file_of_yours_in_the_way_is_named_and_left() {
    let mut shop = Shop::new([writes("src/csv.rs", "csv\n"), FakeTurn::text("Exported.")]).await;
    let asked = shop.finished().await;
    let main = shop.main();
    forge_testkit::write(shop.at(), "src/csv.rs", "yours\n");
    let asked = approval(&shop.client, asked.id).await;
    assert_eq!(way(&asked).in_the_way, ["src/csv.rs"]);
    shop.yes(&asked).await;
    let asked = shop.asks().await;
    let missed = done_ask(&asked).missed.clone().expect("why");
    let files = vec!["src/csv.rs".to_string()];
    assert_eq!(missed.why, NotInWhy::InTheWay { files });
    assert_eq!(shop.main(), main);
    let text = std::fs::read_to_string(shop.at().join("src/csv.rs"));
    assert_eq!(text.expect("yours"), "yours\n");
    assert_eq!(runs(&shop.client).await.len(), 1, "it's no bot's to mend");

    git(shop.at(), &["stash", "-q", "-u"]);
    let asked = approval(&shop.client, asked.id).await;
    assert_eq!(way(&asked).in_the_way, [""; 0]);
    shop.yes(&asked).await;
    shop.in_now(1).await;
    assert_eq!(shop.status(), "");
}

/// The branch is gone, or the folder isn't linked any more: you're told
/// before you answer, and a yes all the same changes nothing.
#[tokio::test(flavor = "multi_thread")]
async fn without_the_branch_or_the_folder_there_is_nowhere_to_bring_it() {
    for unlinked in [false, true] {
        let mut shop =
            Shop::new([writes("src/csv.rs", "csv\n"), FakeTurn::text("Exported.")]).await;
        let asked = shop.finished().await;
        if unlinked {
            // The folder is still the project's, elsewhere.
            let other = project();
            link_folder(&shop.client, "app", other.path()).await;
        } else {
            git(shop.at(), &["checkout", "-q", "-b", "other"]);
            git(shop.at(), &["branch", "-D", "main"]);
        }
        let asked = approval(&shop.client, asked.id).await;
        assert_eq!(
            (way(&asked).gone, way(&asked).unlinked),
            (!unlinked, unlinked)
        );
        shop.yes(&asked).await;
        let asked = shop.asks().await;
        let missed = done_ask(&asked).missed.as_ref().expect("why");
        let why = if unlinked {
            NotInWhy::Unlinked
        } else {
            NotInWhy::Gone
        };
        assert_eq!(missed.why, why);
        assert_eq!(card(&shop.client, 1).await.column, CardColumn::InProgress);
        assert_eq!(runs(&shop.client).await.len(), 1);
    }
}

/// The commit you said yes to is the one that comes in: one after it has
/// you asked anew, before your yes is taken as well as while it comes in.
#[tokio::test(flavor = "multi_thread")]
async fn a_commit_after_your_yes_asks_you_anew() {
    let mut shop = Shop::new([writes("src/csv.rs", "csv\n"), FakeTurn::text("Exported.")]).await;
    let first = shop.finished().await;
    let at = folder_of(&shop.client, 1).await;
    commit(&at, "src/late.rs", "late\n");
    let yes = resolve(&shop.client, first.id, GrantScope::Once, None).await;
    let refused = yes.expect_err("you weren't asked about that one");
    assert!(
        refused.message.contains("the work on card #1 has changed"),
        "{refused:?}"
    );
    let asked = shop.asks().await;
    assert_eq!(done_ask(&asked).changed, Some(DoneChanged::Commit));
    let changed = done_ask(&asked).branch.as_ref().and_then(|b| b.changed);
    assert_eq!(changed.map(|c| c.files), Some(2));

    // While the check runs somebody commits in the copy.
    let lines = "git checkout -qf forge/card-1 && echo x > src/later.rs && git add -A && \
                 git -c user.name=a -c user.email=a@a commit -qm later";
    program(shop.at(), "check.sh", lines);
    let main = shop.main();
    shop.checks(&["./check.sh"]).await;
    shop.yes(&asked).await;
    let asked = shop.asks().await;
    assert_eq!(done_ask(&asked).changed, Some(DoneChanged::Commit));
    assert!(done_ask(&asked).agreed_at_ms.is_some());
    let new = &done_ask(&asked).branch.as_ref().expect("a branch").new;
    assert_eq!(
        new.iter().map(|f| &*f.path).collect::<Vec<_>>(),
        ["src/later.rs"]
    );
    nothing_changed(&shop, &main);
}

/// What only you can mend asks you at once, in Forge's words, and says what
/// a program said apart from them.
#[tokio::test(flavor = "multi_thread")]
async fn a_check_that_doesnt_start_is_yours_to_mend() {
    let mut shop = Shop::new([writes("src/csv.rs", "csv\n"), FakeTurn::text("Exported.")]).await;
    shop.checks(&["cargo-tset --all"]).await;
    let asked = shop.finished().await;
    shop.yes(&asked).await;
    let asked = shop.asks().await;
    let missed = done_ask(&asked).missed.as_ref().expect("why");
    let NotInWhy::Other(trouble) = &missed.why else {
        panic!("{missed:?}");
    };
    let says = "`cargo-tset --all` couldn't be started: there's no such program";
    assert_eq!(trouble.said, says);
    let to_do = trouble.to_do.as_deref().unwrap_or_default();
    assert!(to_do.contains("forge folder change app --check"), "{to_do}");
    assert_eq!(runs(&shop.client).await.len(), 1);
    // Mended, the same yes brings it in.
    shop.checks(&["true"]).await;
    shop.yes(&asked).await;
    shop.in_now(1).await;
}

/// A workflow that ends as a pull request: Forge merges nothing here, and
/// says so before you answer.
#[tokio::test(flavor = "multi_thread")]
async fn a_card_that_ends_as_a_pull_request_merges_nothing() {
    let turns = [writes("src/csv.rs", "csv\n"), FakeTurn::text("Exported.")];
    let mut shop = Shop::with(turns, |f| workflow(f, "ship", FEATURE)).await;
    let main = shop.main();
    let asked = shop.finished().await;
    // forged can't open one yet, so no workflow goes through with that step
    // in it: it's added as you're asked.
    let opens = "\n[[step]]\nkey = \"pr\"\nkind = \"system\"\naction = \"open_pr\"\n\
                 needs = [\"build\"]\n";
    workflow(shop.d.factory_path(), "ship", &format!("{FEATURE}{opens}"));
    reload(&shop.client).await;
    let open = approvals(&shop.client).await;
    let trust = open.iter().find(|a| matches!(a.ask, Ask::Trust(_)));
    let trust = trust.expect("the workflow's change asks").id;
    let trusted = resolve(&shop.client, trust, GrantScope::Once, None).await;
    trusted.expect("it's trusted");
    let yes = resolve(&shop.client, asked.id, GrantScope::Once, None).await;
    yes.expect_err("a yes does something else now");
    let asked = shop.asks().await;
    let branch = done_ask(&asked).branch.as_ref().expect("its branch");
    assert!(
        branch.by_pull_request && branch.comes_in.is_none(),
        "{branch:?}"
    );
    shop.yes(&asked).await;
    let done = card(&shop.client, 1).await;
    assert_eq!((done.column, done.coming), (CardColumn::Done, None));
    eventually("its copy goes", async || {
        let copy = copy_of(&shop.client, 1).await;
        copy.folder.is_none().then_some(())
    })
    .await;
    let left = git(shop.at(), &["show", "forge/card-1:src/csv.rs"]);
    assert_eq!(left, "csv", "its branch stays for the pull request");
    nothing_changed(&shop, &main);
}
