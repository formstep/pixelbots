//! Runtime data stays out of the factory (spec §20 criterion 16): what bots
//! and you do in a factory (memories, notes, cards and their comments, asks,
//! pinned files, runs' journals) is kept in forged's data folder, never in
//! the factory's folder; a workflow run an automation starts adds only its
//! branch to the project, even one holding the factory. So a clone of the
//! factory, without that folder,
//! runs the same bots, channels and skills on another Mac. Secrets, the
//! criterion's other half, are `secrets.rs` and `redaction.rs`.

use crate::automations::{looked, with};
use crate::harness::{
    self, Daemon, MAC, bot_toml, git, last_results, run_answering, run_to_end, stored_asks,
};
use crate::workflows::{until, workflow};
use forge::Client;
use forge_llm::FakeTurn;
use forge_proto::{
    ArtifactInfo, ArtifactListParams, ArtifactPinParams, BotInfo, CardInfo, ChannelInfo,
    FactoryParams, GrantScope, MemoryList, MemoryListParams, WorkflowRunInfo, WorkflowStatus,
    method,
};
use serde_json::json;
use std::path::Path;

const SKILL: &str = "---\nname: test-design\ndescription: How to design tests.\n---\n# Test design\n\nOne behaviour per test.\n";
const MEMORY: &str = "Seed the test database first.";
const NOTE: &str = "The glossary says account now.";
const CARD: &str = "Flaky checkout tests";
const COMMENT: &str = "Seen it fail twice.";

/// The factory as its repository holds it, committed: a skill the
/// developer uses, a glossary, and comments the developer makes freely.
fn committed(f: &Path) {
    forge_testkit::write(f, "skills/test-design/SKILL.md", SKILL);
    forge_testkit::write(
        f,
        "knowledge/GLOSSARY.md",
        "# Glossary\n\nAccount: who pays.\n",
    );
    bot_toml(
        f,
        "developer",
        "[context]\nskills = [\"test-design\"]\n\n[permissions.board]\ncomment = \"always\"",
    );
    git(f, &["init", "-q"]);
    git(f, &["add", "."]);
    git(f, &["commit", "-qm", "the factory"]);
}

/// Every file and folder in `root` outside `.git`, sorted; a folder ends
/// with `/`, so an empty one Forge made shows too.
fn tree(root: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut todo = vec![root.to_path_buf()];
    while let Some(dir) = todo.pop() {
        for entry in std::fs::read_dir(&dir).expect("the folder reads") {
            let path = entry.expect("an entry").path();
            let rel = path
                .strip_prefix(root)
                .expect("inside the root")
                .display()
                .to_string();
            if rel == ".git" {
                continue;
            }
            if path.symlink_metadata().expect("its metadata").is_dir() {
                found.push(format!("{rel}/"));
                todo.push(path);
            } else {
                found.push(rel);
            }
        }
    }
    found.sort();
    found
}

/// What git sees in the checkout at `dir` that isn't committed, ignored
/// files too: empty when there's nothing.
fn status(dir: &Path) -> String {
    let all = ["--ignored", "--untracked-files=all"];
    git(dir, &[&["status", "--porcelain"][..], &all].concat())
}

/// Every ref in the repository at `dir`, sorted.
fn refs(dir: &Path) -> Vec<String> {
    let listed = git(dir, &["for-each-ref", "--format=%(refname)"]);
    let mut refs: Vec<String> = listed.lines().map(String::from).collect();
    refs.sort();
    refs
}

fn save_memory() -> FakeTurn {
    FakeTurn::call(
        "",
        "save_memory",
        &json!({ "text": MEMORY, "tags": ["db"] }),
    )
}

fn read_skill() -> FakeTurn {
    FakeTurn::call("", "read_skill", &json!({ "skill": "test-design" }))
}

async fn bots(client: &Client) -> Vec<(String, String, String)> {
    let listed: Vec<BotInfo> = client
        .call(method::BOT_LIST, FactoryParams { factory: None })
        .await
        .expect("bot.list");
    listed
        .into_iter()
        .map(|b| (b.id, b.name, b.description))
        .collect()
}

async fn channels(client: &Client) -> Vec<ChannelInfo> {
    client
        .call(method::CHANNEL_LIST, FactoryParams { factory: None })
        .await
        .expect("channel.list")
}

async fn memories(client: &Client) -> u32 {
    let kept: MemoryList = client
        .call(
            method::MEMORY_LIST,
            MemoryListParams {
                factory: None,
                bot: "developer".into(),
                least_used: false,
                limit: None,
            },
        )
        .await
        .expect("memory.list");
    kept.count
}

/// The system prompt of the model's first request.
fn system_prompt(d: &Daemon) -> String {
    d.fake.requests()[0].messages[0].content.clone()
}

/// The model saves a memory, leaves product-owner a note, makes a card and
/// comments on it.
fn one_of_each() -> Vec<FakeTurn> {
    vec![
        save_memory(),
        FakeTurn::call(
            "",
            "leave_note",
            &json!({ "bot": "product-owner", "text": NOTE }),
        ),
        FakeTurn::call(
            "",
            "create_card",
            &json!({ "title": CARD, "reason": "found it" }),
        ),
        FakeTurn::call(
            "",
            "comment_on_card",
            &json!({ "card": 1, "text": COMMENT, "reason": "to say so" }),
        ),
        FakeTurn::text("Done."),
    ]
}

/// Pin the factory's glossary, as you would on its Files page.
async fn pin_the_glossary(client: &Client) {
    let files: Vec<ArtifactInfo> = client
        .call(method::ARTIFACT_LIST, ArtifactListParams { factory: None })
        .await
        .expect("artifact.list");
    let glossary = files
        .iter()
        .find(|a| a.path.as_deref() == Some("knowledge/GLOSSARY.md"))
        .expect("the glossary is listed");
    let pinned: ArtifactInfo = client
        .call(
            method::ARTIFACT_PIN,
            ArtifactPinParams {
                factory: None,
                id: glossary.id,
                pinned: true,
            },
        )
        .await
        .expect("artifact.pin");
    assert!(pinned.pinned);
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_kept_at_runtime_is_written_in_the_factorys_folder() {
    let mut written = Vec::new();
    let mut d = Daemon::start_with(one_of_each(), |f| {
        committed(f);
        written = tree(f);
    })
    .await;
    let head = git(d.factory_path(), &["rev-parse", "HEAD"]);
    let project = tempfile::tempdir().expect("a project");
    d.link(project.path()).await;
    let (client, mut notes) = d.watcher().await;

    // A run saves a memory, leaves a note, makes a card (asked about and
    // allowed) and comments on it; you pin a file.
    let run = run_answering(
        &client,
        &mut notes,
        "@developer remember it, tell the product owner and file it",
        &[(GrantScope::Once, None)],
        "completed",
    )
    .await;
    let said = last_results(&d);
    let expected = [
        "Saved as memory 1",
        "Left note 1 for product-owner",
        "Made card #1",
        "Commented on card #1",
    ];
    assert_eq!(said.len(), expected.len(), "{said:?}");
    for (said, what) in said.iter().zip(expected) {
        assert!(said.starts_with(what), "{what}: {said}");
    }
    pin_the_glossary(&client).await;
    let run_id = run.run.id.clone();
    let journal = d
        .store()
        .read(move |c| forge_store::run_messages::list(c, &run_id))
        .await
        .expect("the run's journal");
    assert!(
        journal
            .iter()
            .any(|m| m.content.starts_with("Commented on card #1")),
        "the journal holds the run's calls: {journal:?}"
    );
    // Stopped, forged has written all it will.
    let asks = stored_asks(&mut d).await;
    assert_eq!(asks.len(), 1, "{asks:?}");

    // The factory's folder holds only what the test wrote, and nothing was
    // committed.
    let f = d.factory_path();
    assert_eq!(tree(f), written, "the factory's folder changed");
    assert_eq!(status(f), "");
    assert_eq!(
        git(f, &["rev-parse", "HEAD"]),
        head,
        "nothing was committed"
    );

    // It's all in the data folder, the store and the link beside it.
    let data = d.home.path().join("factories/test-factory");
    for kept in ["forge.db", "local.toml"] {
        assert!(data.join(kept).is_file(), "no {kept} in the data folder");
    }
    let stored = d.stored();
    for text in [MEMORY, NOTE, CARD, COMMENT] {
        assert!(stored.contains(text), "`{text}` isn't in forge.db");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_clone_of_the_factory_runs_the_same_bots_channels_and_skills() {
    let mine = Daemon::start_with(
        [save_memory(), read_skill(), FakeTurn::text("Done.")],
        committed,
    )
    .await;
    let (client, mut notes) = mine.watcher().await;
    run_to_end(&client, &mut notes, "@developer write tests", "completed").await;
    assert_eq!(memories(&client).await, 1);

    // Someone else clones the factory: its repository, no data folder.
    let clone = tempfile::tempdir().expect("their folder");
    let origin = mine.factory_path().display().to_string();
    git(clone.path(), &["clone", "-q", &origin, "."]);
    let theirs = Daemon::start_in([read_skill(), FakeTurn::text("Done.")], clone).await;
    assert_ne!(theirs.home.path(), mine.home.path());
    let (their_client, mut their_notes) = theirs.watcher().await;

    assert_eq!(bots(&their_client).await, bots(&client).await);
    assert_eq!(channels(&their_client).await, channels(&client).await);
    let ran = run_to_end(
        &their_client,
        &mut their_notes,
        "@developer write tests",
        "completed",
    )
    .await;
    assert_eq!(ran.run.number, 1, "none of my runs came with it");
    assert_eq!(memories(&their_client).await, 0, "nor my memories");

    // The same skill, told and read alike.
    let listed = "- `test-design`: How to design tests.";
    for d in [&mine, &theirs] {
        assert!(system_prompt(d).contains(listed), "{}", system_prompt(d));
    }
    let read = format!("skills/test-design/SKILL.md:\n{SKILL}");
    assert_eq!(last_results(&mine).last(), Some(&read));
    assert_eq!(last_results(&theirs).last(), Some(&read));
}

/// When a card is made, start `card`, whose step writes a file.
const ON_CARD: &str = "[trigger]\non = \"card\"\nevents = [\"created\"]\n\n[action]\n\
                       workflow = \"card\"\n";
const CARD_WORKFLOW: &str = "input = \"card\"\nworkspace = \"branch\"\n\n[[step]]\n\
                             key = \"build\"\nkind = \"bot\"\nbot = \"developer\"\n\
                             instruction = \"Build it.\"\n";
const CSV: &str = "pub fn csv() {}\n";

/// The first workflow run, once there is one.
async fn first_workflow_run(client: &Client) -> WorkflowRunInfo {
    tokio::time::timeout(harness::WAIT, async {
        loop {
            let runs: Vec<WorkflowRunInfo> = client
                .call(method::WORKFLOW_RUNS, json!({ "limit": 10 }))
                .await
                .expect("workflow runs");
            if let Some(run) = runs.into_iter().next() {
                return run;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("the automation starts the workflow")
}

/// As Forge's own repository holds its factory, in its `forge-dev/`
/// folder: an automation starts a workflow whose step changes the project
/// on the run's branch. The branch is all that's new in the project's
/// repository; its checkout and the factory's folder are as committed.
#[tokio::test(flavor = "multi_thread")]
async fn a_workflow_an_automation_starts_leaves_a_factory_in_its_project_as_committed() {
    let write = FakeTurn::call(
        "",
        "write_file",
        &json!({ "path": "src/csv.rs", "content": CSV }),
    );
    let mut written = Vec::new();
    let d = Daemon::start_nested([write, FakeTurn::text("Built.")], |p| {
        let f = p.join("forge-dev");
        with(MAC, &[("on-card", ON_CARD)])(&f);
        workflow(&f, "card", CARD_WORKFLOW);
        harness::file_permissions(&f, "developer", "read = \"always\"\nwrite = \"always\"");
        forge_testkit::write(p, "src/lib.rs", "fn one() {}\n");
        git(p, &["init", "-q", "-b", "main"]);
        git(p, &["add", "."]);
        git(p, &["commit", "-qm", "the project and its factory"]);
        written = tree(&f);
    })
    .await;
    let project = d.root.path();
    d.link(project).await;
    looked(&d).await;
    let head = git(project, &["rev-parse", "HEAD"]);
    let before = refs(project);
    let client = d.client().await;

    let _: CardInfo = client
        .call(
            method::CARD_CREATE,
            json!({ "project": "app", "title": "Export CSV" }),
        )
        .await
        .expect("a card");
    let started = first_workflow_run(&client).await;
    let done = until(&client, started.number, WorkflowStatus::Completed).await;
    assert_eq!(
        done.card,
        Some(1),
        "the automation started it from the card"
    );
    let branch = done.branch.expect("the run's branch");

    // The step's work is on the run's branch, and only there.
    let file = format!("{branch}:src/csv.rs");
    assert_eq!(git(project, &["show", &file]), CSV.trim_end());
    let mut after = before.clone();
    after.push(format!("refs/heads/{branch}"));
    after.sort();
    assert_eq!(refs(project), after, "the run's branch is the only new ref");
    assert_eq!(git(project, &["rev-parse", "HEAD"]), head);
    assert_eq!(git(project, &["branch", "--show-current"]), "main");
    assert_eq!(status(project), "", "the project's checkout changed");
    assert_eq!(
        tree(d.factory_path()),
        written,
        "the factory's folder changed"
    );
}
