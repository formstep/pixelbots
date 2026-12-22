//! The wording check, `glossary_lint` (spec §9.3 step 7, ADR 18): forged
//! reads the lines a run's branch adds from its base and fails on a word
//! the factory's glossary avoids, never the branch's glossary. A glossary
//! with no avoid list avoids nothing; one forged can't read asks you.

use crate::automations::{commit, project};
use crate::harness::{self, Daemon};
use crate::workflow_checks::run_it;
use crate::workflows::{tried, workflow};
use forge_llm::FakeTurn;
use forge_proto::{AttemptStatus, WorkflowStatus};
use std::path::Path;

const GLOSSARY: &str = "# Glossary

| Term | Meaning | Avoid |
|---|---|---|
| Card | A unit of work on the board. | task, `work item` |
| Run | One bot working. | |
";

/// The developer writes `content` to `path`.
fn writes(path: &str, content: &str) -> FakeTurn {
    FakeTurn::call(
        "",
        "write_file",
        &serde_json::json!({ "path": path, "content": content }),
    )
}

/// A workflow `w` on a branch: the developer's `build`, then the wording
/// check, with `rest` after it; the factory's glossary is `glossary`.
fn linted(factory: &Path, glossary: Option<&str>, rest: &str) {
    let text = format!(
        "workspace = \"branch\"\nattempts = 2\n\n[[step]]\nkey = \"build\"\nkind = \"bot\"\n\
         bot = \"developer\"\n\n[[step]]\nkey = \"wording\"\nkind = \"check\"\n\
         run = \"glossary_lint\"\nneeds = [\"build\"]\n{rest}"
    );
    workflow(factory, "w", &text);
    harness::file_permissions(
        factory,
        "developer",
        "read = \"always\"\nwrite = \"always\"",
    );
    if let Some(glossary) = glossary {
        forge_testkit::write(factory, "knowledge/GLOSSARY.md", glossary);
    }
}

/// What the wording check's passed attempt said it found.
async fn summary(d: &Daemon) -> String {
    let read = |c: &forge_store::Connection| {
        let sql = "SELECT outputs FROM workflow_steps WHERE step = 'wording' AND status = 'passed'";
        Ok(c.query_row(sql, [], |r| r.get::<_, String>(0))?)
    };
    d.store().read(read).await.expect("a passed check")
}

fn said(d: &Daemon, request: usize) -> String {
    let asked = &d.fake.requests()[request].messages;
    asked.iter().map(|m| m.content.as_str()).collect()
}

/// A line the branch adds with an avoided word fails the check, which
/// says where and sends the work back; what the base had already, and a
/// word inside a longer one, aren't the branch's doing.
#[tokio::test(flavor = "multi_thread")]
async fn an_added_avoided_word_fails_the_wording_check() {
    let turns = [
        writes(
            "src/a.rs",
            "// pick a task\n// tasks and task_id are fine\n",
        ),
        FakeTurn::text("Built."),
        FakeTurn::call("", "read_file", &serde_json::json!({ "path": "src/a.rs" })),
        writes(
            "src/a.rs",
            "// pick a card\n// tasks and task_id are fine\n",
        ),
        FakeTurn::text("Fixed."),
    ];
    let d = Daemon::start_with(turns, |f| {
        linted(f, Some(GLOSSARY), "on_fail = \"retry:build\"\n");
    })
    .await;
    let dir = project();
    commit(dir.path(), "src/old.rs", "// an old task\n");

    let done = run_it(&d, dir.path(), WorkflowStatus::Completed).await;
    let (passed, failed) = (AttemptStatus::Passed, AttemptStatus::Failed);
    let all = [
        ("build", 1, passed),
        ("wording", 1, failed),
        ("build", 2, passed),
        ("wording", 2, passed),
    ];
    assert_eq!(tried(&done), all);
    let why = done.attempts[1].error.clone().unwrap_or_default();
    assert_eq!(
        why,
        "1 use of a word the glossary avoids:\nsrc/a.rs:1: `task`, say Card"
    );
    let again = said(&d, 2);
    assert!(
        again.contains("The check `wording` failed and sent the work back to this step."),
        "{again}"
    );
    assert!(again.contains("src/a.rs:1: `task`, say Card"), "{again}");
    let passed = summary(&d).await;
    assert!(
        passed.contains("uses any of the 2 words the glossary avoids"),
        "{passed}"
    );
}

/// The list is the factory's: a branch that writes its own glossary, with
/// no avoided word, changes nothing, and its glossary's lines are no use
/// of a word.
#[tokio::test(flavor = "multi_thread")]
async fn the_wording_check_reads_the_factorys_glossary_never_the_branchs() {
    let theirs = "| Term | Meaning | Avoid |\n|---|---|---|\n| Card | a task | |\n";
    let turns = [
        writes("knowledge/GLOSSARY.md", theirs),
        writes("src/a.rs", "// a work item\n"),
        FakeTurn::text("Built."),
    ];
    let d = Daemon::start_with(turns, |f| linted(f, Some(GLOSSARY), "attempts = 1\n")).await;
    let held = run_it(&d, project().path(), WorkflowStatus::Paused).await;
    let failed = AttemptStatus::Failed;
    assert_eq!(tried(&held)[1], ("wording", 1, failed));
    let why = held.attempts[1].error.clone().unwrap_or_default();
    assert_eq!(
        why,
        "1 use of a word the glossary avoids:\nsrc/a.rs:1: `work item`, say Card"
    );
}

/// A glossary that avoids nothing, or no glossary, passes the check; one
/// forged can't read asks you, as no attempt mends it.
#[tokio::test(flavor = "multi_thread")]
async fn a_glossary_with_no_avoid_list_passes_and_one_forged_cant_read_asks_you() {
    let plain = "| Term | Meaning |\n|---|---|\n| Card | a unit of work |\n";
    for (glossary, summary) in [
        (None, "The factory has no glossary"),
        (Some(plain), "The glossary avoids no word"),
    ] {
        let turns = [writes("src/a.rs", "// a task\n"), FakeTurn::text("Built.")];
        let d = Daemon::start_with(turns, |f| linted(f, glossary, "")).await;
        run_it(&d, project().path(), WorkflowStatus::Completed).await;
        let outputs = self::summary(&d).await;
        assert!(outputs.contains(summary), "{outputs}");
    }

    let broken = "| Term | Meaning | Avoid |\n|---|---|---|\n| Card | a unit of work |\n";
    let turns = [FakeTurn::text("Built.")];
    let d = Daemon::start_with(turns, |f| linted(f, Some(broken), "")).await;
    let paused = run_it(&d, project().path(), WorkflowStatus::Paused).await;
    let why = paused.error.clone().unwrap_or_default();
    assert!(why.contains("step `wording` couldn't be checked:"), "{why}");
    assert!(
        why.contains("line 3: its row has 2 cells where its table's header has 3"),
        "{why}"
    );
    let failed = AttemptStatus::Failed;
    assert_eq!(tried(&paused)[1], ("wording", 1, failed), "not tried again");
}
