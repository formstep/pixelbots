//! The agent loop (spec §7.4): model turns, tool calls as journaled steps,
//! results back to the model, and what happens to a call cut off by a crash.

use crate::harness::{
    Daemon, approval_notices, event, events, file_permissions, next_ask_of, permission, post,
    resolve, resume_note, run_answering, run_detail, run_to_end, tool_results,
};
use forge_llm::FakeTurn;
use forge_proto::{
    ApprovalKind, ApprovalNotice, AskTarget, AskedWrite, DiffKind, FileOp, GrantScope, RunParams,
    RunSummary, StepKind, StepStatus, method,
};
use serde_json::json;
use std::path::Path;

const UNKNOWN_OUTCOME: &str =
    "Pixelbots stopped while this was running; check the state before retrying.";

/// A project folder with one source file and a `.git`.
fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("temp project");
    forge_testkit::write(dir.path(), "src/lib.rs", "fn broken() {}\n");
    forge_testkit::write(dir.path(), ".git/config", "[core]\n");
    dir
}

fn developer_may_change_files(factory: &Path) {
    file_permissions(
        factory,
        "developer",
        "read = \"always\"\nwrite = \"always\"\ndelete = \"always\"",
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bot_reads_and_changes_files_in_your_checkout() {
    let d = Daemon::start_with(
        [
            FakeTurn::call(
                "Let me look.",
                "read_file",
                &json!({ "path": "src/lib.rs" }),
            ),
            FakeTurn::call(
                "",
                "write_file",
                &json!({ "path": "src/lib.rs", "content": "fn fixed() {}\n" }),
            ),
            FakeTurn::text("Fixed it."),
        ],
        developer_may_change_files,
    )
    .await;
    let dir = project();
    let real = d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;

    let run = run_to_end(&client, &mut notes, "@developer fix lib.rs", "completed").await;

    assert_eq!(
        std::fs::read_to_string(dir.path().join("src/lib.rs")).unwrap(),
        "fn fixed() {}\n"
    );
    let journal: Vec<(StepKind, Option<&str>, StepStatus)> = run
        .steps
        .iter()
        .map(|s| (s.kind, s.tool.as_deref(), s.status))
        .collect();
    assert_eq!(
        journal,
        [
            (StepKind::ModelCall, None, StepStatus::Finished),
            (StepKind::ToolCall, Some("read_file"), StepStatus::Finished),
            (StepKind::ModelCall, None, StepStatus::Finished),
            (StepKind::ToolCall, Some("write_file"), StepStatus::Finished),
            (StepKind::ModelCall, None, StepStatus::Finished),
        ]
    );
    assert_eq!(
        run.steps[3].summary.as_deref(),
        Some("write_file src/lib.rs")
    );

    let requests = d.fake.requests();
    assert_eq!(requests.len(), 3);
    let offered: Vec<&str> = requests[0].tools.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(
        offered,
        [
            "read_file",
            "list_files",
            "search_files",
            "write_file",
            "edit_file",
            "delete_file",
            "run_command",
            "create_card",
            "comment_on_card",
            "move_card",
            "edit_card",
            "read_knowledge",
            "propose_new_skill",
            "save_memory",
            "drop_memory",
            "judge_memories",
            "find_memories",
            "leave_note",
            "list_kept_files",
            "read_kept_file",
            "write_kept_file",
            "remove_kept_file",
            "ask_bot",
            "ask_you"
        ]
    );
    let told = &requests[0].messages[0].content;
    assert!(told.contains("project `test-factory`"), "{told}");
    assert_eq!(tool_results(&requests[1].messages), ["fn broken() {}\n"]);
    assert_eq!(
        tool_results(&requests[2].messages),
        ["fn broken() {}\n", "Wrote `src/lib.rs` (1 lines)."]
    );

    // The write is in the log.
    let log = events(&client).await;
    let written = log
        .iter()
        .find(|e| e.kind == "file.written")
        .expect("a file.written event");
    assert_eq!(written.subject, format!("run:{}", run.run.number));
    assert_eq!(
        written.data["path"],
        real.join("src/lib.rs").display().to_string()
    );
}

/// A bot finds code with `search_files` and changes a line with
/// `edit_file`, no command to ask about; each edit asks as a write does,
/// showing the lines that change, and a second edit needs no read between.
#[tokio::test(flavor = "multi_thread")]
async fn a_bot_finds_code_and_edits_it_in_place() {
    let edit = |old: &str, new: &str| {
        FakeTurn::call(
            "",
            "edit_file",
            &json!({ "path": "src/lib.rs", "old_string": old, "new_string": new }),
        )
    };
    let d = Daemon::start_with(
        [
            FakeTurn::call(
                "Where is it?",
                "search_files",
                &json!({ "pattern": r"fn \w+\(", "name": "*.rs" }),
            ),
            FakeTurn::call("", "read_file", &json!({ "path": "src/lib.rs" })),
            edit("broken", "fixed"),
            edit("{}", "{ 1 }"),
            // One that can't be made is refused, not asked about.
            edit("not in the file", "x"),
            FakeTurn::text("Fixed it."),
        ],
        |f| file_permissions(f, "developer", "read = \"always\"\nwrite = \"ask\""),
    )
    .await;
    let dir = project();
    forge_testkit::write(dir.path(), ".git/hooks/x.rs", "fn hidden() {}\n");
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;

    let posted = post(&client, "all", "@developer fix lib.rs").await;
    for (old, new) in [
        ("fn broken() {}", "fn fixed() {}"),
        ("fn fixed() {}", "fn fixed() { 1 }"),
    ] {
        let asked = next_ask_of(&client, &mut notes, ApprovalKind::Permission).await;
        let AskTarget::File { op, path, write } = &permission(&asked).target else {
            panic!("a file ask: {asked:?}");
        };
        assert_eq!((*op, path.as_str()), (FileOp::Write, "src/lib.rs"));
        let write = write.as_ref().expect("the lines it changes");
        assert!(!write.new);
        assert_eq!(
            changed(write),
            [(DiffKind::Removed, old), (DiffKind::Added, new)]
        );
        resolve(&client, asked.id, GrantScope::Once, None)
            .await
            .expect("OK'd");
    }
    let number = posted.runs[0].number;
    event(&mut notes, "run.completed", &format!("run:{number}")).await;
    let run = run_detail(&client, number).await;

    assert_eq!(
        std::fs::read_to_string(dir.path().join("src/lib.rs")).unwrap(),
        "fn fixed() { 1 }\n"
    );
    let summaries: Vec<&str> = run
        .steps
        .iter()
        .filter_map(|s| s.summary.as_deref())
        .collect();
    assert!(
        summaries.contains(&r"search_files fn \w+\( in .")
            && summaries.contains(&"edit_file src/lib.rs"),
        "{summaries:?}"
    );
    let requests = d.fake.requests();
    let results = tool_results(&requests[requests.len() - 1].messages);
    assert_eq!(
        results,
        [
            "src/lib.rs:1: fn broken() {}",
            "fn broken() {}\n",
            "Edited `src/lib.rs` at line 1.",
            "Edited `src/lib.rs` at line 1.",
            "`old_string` isn't in `src/lib.rs`. Give it exactly as the file has it, spaces and \
             line ends too; read the file again if you're not sure.",
        ]
    );
}

/// A search that needs your OK asks to read its folder: what the OK
/// covers, which is more than the lines the bot is then shown. One that
/// can't run isn't asked about.
#[tokio::test(flavor = "multi_thread")]
async fn a_search_asks_to_read_its_folder() {
    let d = Daemon::start_with(
        [
            FakeTurn::call(
                "",
                "search_files",
                &json!({ "pattern": "fn (", "path": "." }),
            ),
            FakeTurn::call(
                "",
                "search_files",
                &json!({ "pattern": "fn", "path": "src" }),
            ),
            FakeTurn::text("Done."),
        ],
        |f| file_permissions(f, "developer", "read = \"ask\""),
    )
    .await;
    let dir = project();
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    let posted = post(&client, "all", "@developer find functions").await;
    let asked = next_ask_of(&client, &mut notes, ApprovalKind::Permission).await;
    let ask = permission(&asked);
    assert_eq!(ask.tool, "search_files");
    assert_eq!(
        ask.target,
        AskTarget::File {
            op: FileOp::Read,
            path: "src".into(),
            write: None
        }
    );
    let notices = approval_notices(&client, "all").await;
    assert!(
        matches!(&*notices, [ApprovalNotice::Asks { what, .. }] if what == "developer asks to read `src`"),
        "{notices:?}"
    );
    resolve(&client, asked.id, GrantScope::Once, None)
        .await
        .expect("OK'd");
    let number = posted.runs[0].number;
    event(&mut notes, "run.completed", &format!("run:{number}")).await;
    let requests = d.fake.requests();
    let results = tool_results(&requests[requests.len() - 1].messages);
    assert_eq!(results.len(), 2, "{results:?}");
    assert!(
        results[0].starts_with("`pattern` isn't a regular expression Forge can use"),
        "{results:?}"
    );
    assert_eq!(results[1], "src/lib.rs:1: fn broken() {}");
}

/// The lines an ask to write shows going and coming.
fn changed(write: &AskedWrite) -> Vec<(DiffKind, &str)> {
    write
        .diff
        .iter()
        .filter(|l| l.kind != DiffKind::Kept)
        .map(|l| (l.kind, l.text.as_str()))
        .collect()
}

/// An OK covers the edit its ask showed. Where the text is found depends
/// on what's hidden: a `.env` changed while the ask waits can hide the
/// place shown and show another, and the edit then isn't made.
#[tokio::test(flavor = "multi_thread")]
async fn an_ok_edits_only_the_place_its_ask_showed() {
    let d = Daemon::start_with(
        [
            FakeTurn::call("", "read_file", &json!({ "path": "src/lib.rs" })),
            FakeTurn::call(
                "",
                "edit_file",
                &json!({ "path": "src/lib.rs", "old_string": "let a = 1;", "new_string": "let a = 2;" }),
            ),
            FakeTurn::text("Done."),
        ],
        |f| file_permissions(f, "developer", "read = \"always\"\nwrite = \"ask\""),
    )
    .await;
    let dir = project();
    let lib = "let a = 1; // one\ntoken = let a = 1; // two\n";
    forge_testkit::write(dir.path(), "src/lib.rs", lib);
    forge_testkit::write(dir.path(), ".env", "T=\"let a = 1; // two\"\n");
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;

    let posted = post(&client, "all", "@developer bump a").await;
    let asked = next_ask_of(&client, &mut notes, ApprovalKind::Permission).await;
    let AskTarget::File { write, .. } = &permission(&asked).target else {
        panic!("a file ask: {asked:?}");
    };
    assert_eq!(
        changed(write.as_ref().expect("the lines it changes")),
        [
            (DiffKind::Removed, "let a = 1; // one"),
            (DiffKind::Added, "let a = 2; // one")
        ]
    );
    // Now the first line is hidden and the second shown.
    forge_testkit::write(dir.path(), ".env", "T=\"let a = 1; // one\"\n");
    resolve(&client, asked.id, GrantScope::Once, None)
        .await
        .expect("OK'd");
    let number = posted.runs[0].number;
    event(&mut notes, "run.completed", &format!("run:{number}")).await;

    assert_eq!(
        std::fs::read_to_string(dir.path().join("src/lib.rs")).unwrap(),
        lib
    );
    let requests = d.fake.requests();
    let results = tool_results(&requests[requests.len() - 1].messages);
    assert!(
        results[1].starts_with("Nothing was done: it would change `src/lib.rs` otherwise"),
        "{results:?}"
    );
}

/// An OK covers the write its ask showed: a file that went while the ask
/// waited isn't made again in its place.
#[tokio::test(flavor = "multi_thread")]
async fn an_ok_writes_only_what_its_ask_showed() {
    let d = Daemon::start_with(
        [
            FakeTurn::call("", "read_file", &json!({ "path": "src/lib.rs" })),
            FakeTurn::call(
                "",
                "write_file",
                &json!({ "path": "src/lib.rs", "content": "fn fixed() {}\n" }),
            ),
            FakeTurn::text("Done."),
        ],
        |f| file_permissions(f, "developer", "read = \"always\"\nwrite = \"ask\""),
    )
    .await;
    let dir = project();
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;

    let posted = post(&client, "all", "@developer fix lib.rs").await;
    let asked = next_ask_of(&client, &mut notes, ApprovalKind::Permission).await;
    std::fs::remove_file(dir.path().join("src/lib.rs")).unwrap();
    resolve(&client, asked.id, GrantScope::Once, None)
        .await
        .expect("OK'd");
    let number = posted.runs[0].number;
    event(&mut notes, "run.completed", &format!("run:{number}")).await;

    assert!(!dir.path().join("src/lib.rs").exists());
    let requests = d.fake.requests();
    let results = tool_results(&requests[requests.len() - 1].messages);
    assert!(
        results[1].starts_with("Nothing was done: it would change `src/lib.rs` otherwise"),
        "{results:?}"
    );
}

/// An OK'd write of a long change goes ahead: what the ask stored, the
/// diff cut short, is what it would change still.
#[tokio::test(flavor = "multi_thread")]
async fn an_ok_writes_a_long_change_its_ask_showed() {
    let lines = |name: &str| -> String {
        (0..400)
            .map(|n| format!("let {name}{n} = {n};\n"))
            .collect::<Vec<_>>()
            .concat()
    };
    let (old, new) = (lines("a"), lines("b"));
    let d = Daemon::start_with(
        [
            FakeTurn::call("", "read_file", &json!({ "path": "src/long.rs" })),
            FakeTurn::call(
                "",
                "write_file",
                &json!({ "path": "src/long.rs", "content": new }),
            ),
            FakeTurn::text("Done."),
        ],
        |f| file_permissions(f, "developer", "read = \"always\"\nwrite = \"ask\""),
    )
    .await;
    let dir = project();
    forge_testkit::write(dir.path(), "src/long.rs", &old);
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;

    let posted = post(&client, "all", "@developer rename them").await;
    let asked = next_ask_of(&client, &mut notes, ApprovalKind::Permission).await;
    let AskTarget::File { write, .. } = &permission(&asked).target else {
        panic!("a file ask: {asked:?}");
    };
    assert!(write.as_ref().is_some_and(|w| w.more > 0), "{write:?}");
    resolve(&client, asked.id, GrantScope::Once, None)
        .await
        .expect("OK'd");
    let number = posted.runs[0].number;
    event(&mut notes, "run.completed", &format!("run:{number}")).await;

    assert_eq!(
        std::fs::read_to_string(dir.path().join("src/long.rs")).unwrap(),
        new
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn refused_calls_are_answered_and_the_run_goes_on() {
    let d = Daemon::start_with(
        [
            FakeTurn::calls(
                "",
                &[
                    ("rm_rf", &json!({})),
                    ("read_file", &json!({ "file": "src/lib.rs" })),
                    (
                        "write_file",
                        &json!({ "path": ".GIT/config", "content": "x" }),
                    ),
                    ("delete_file", &json!({ "path": "src/lib.rs" })),
                    ("read_file", &json!({ "path": "src/lib.rs" })),
                    ("delete_file", &json!({ "path": "src/lib.rs" })),
                ],
            ),
            FakeTurn::text("I can't do that."),
        ],
        // Reads and writes allowed, deletes still `ask` (the default).
        |f| file_permissions(f, "developer", "read = \"always\"\nwrite = \"always\""),
    )
    .await;
    let dir = project();
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;

    // A delete of a file it hasn't read is refused without asking; after
    // reading it, the delete asks, and you deny it.
    let run = run_answering(
        &client,
        &mut notes,
        "@developer clean up",
        &[(GrantScope::Deny, None)],
        "completed",
    )
    .await;

    let results = tool_results(&d.fake.requests()[1].messages);
    assert!(
        results[0].starts_with("There's no tool `rm_rf`"),
        "{results:?}"
    );
    assert!(results[1].contains("aren't valid"), "{results:?}");
    assert!(results[2].contains("inside .git"), "{results:?}");
    assert_eq!(
        results[3],
        "`src/lib.rs` exists and you haven't read it; read it first."
    );
    assert_eq!(
        results[5],
        "You denied this; nothing was run. Don't try it another way; ask in the chat if you \
         need it."
    );
    let failed = run
        .steps
        .iter()
        .filter(|s| s.kind == StepKind::ToolCall && s.status == StepStatus::Failed)
        .count();
    assert_eq!(failed, 5);
    assert_eq!(
        std::fs::read_to_string(dir.path().join(".git/config")).unwrap(),
        "[core]\n"
    );
    assert!(dir.path().join("src/lib.rs").exists());
}

/// A project without a folder has a board all the same: only the board
/// tools are offered, and a file tool isn't run.
#[tokio::test(flavor = "multi_thread")]
async fn without_a_folder_no_file_or_command_tools_are_offered_or_run() {
    let d = Daemon::start_with(
        [
            FakeTurn::call("", "list_files", &json!({})),
            FakeTurn::text("No folder here."),
        ],
        developer_may_change_files,
    )
    .await;
    let (client, mut notes) = d.watcher().await;

    run_to_end(&client, &mut notes, "@developer look around", "completed").await;

    let requests = d.fake.requests();
    let offered: Vec<&str> = requests[0].tools.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(
        offered,
        [
            "create_card",
            "comment_on_card",
            "move_card",
            "edit_card",
            "read_knowledge",
            "propose_new_skill",
            "save_memory",
            "drop_memory",
            "judge_memories",
            "find_memories",
            "leave_note",
            "list_kept_files",
            "read_kept_file",
            "write_kept_file",
            "remove_kept_file",
            "ask_bot",
            "ask_you"
        ]
    );
    assert_eq!(
        tool_results(&requests[1].messages),
        [
            "This run's project has no folder to work in; the person can link one with `pixelbots \
             folder link` and give it to the project with `pixelbots project change --folder`."
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_tool_call_budget_stops_a_runaway_run() {
    let d = Daemon::start_with(
        (0..3).map(|_| FakeTurn::call("", "list_files", &json!({}))),
        |f| {
            developer_may_change_files(f);
            let toml = f.join("forge.toml");
            let mut text = std::fs::read_to_string(&toml).unwrap();
            text.push_str("\n[budgets]\nrun_tool_calls = 2\n");
            std::fs::write(toml, text).unwrap();
        },
    )
    .await;
    let dir = project();
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;

    // forge.toml's budget holds for every bot without its own: the run
    // waits and asks; stopping it ends the loop (spec §7.3).
    let number = post(&client, "all", "@developer loop").await.runs[0].number;
    let asked = event(&mut notes, "approval.requested", "approval:1").await;
    assert_eq!(asked.data["kind"], "budget");
    resolve(&client, 1, GrantScope::Deny, None)
        .await
        .expect("stop it");
    event(&mut notes, "run.cancelled", &format!("run:{number}")).await;
    let run = run_detail(&client, number).await;
    assert_eq!(
        run.run.error.as_deref(),
        Some("stopped at its tool-call budget (2 calls)")
    );
    let calls = run
        .steps
        .iter()
        .filter(|s| s.kind == StepKind::ToolCall)
        .count();
    assert_eq!(calls, 2);
}

/// After a crash, a call that was running isn't run again: the model is told
/// to check. A call its session never made is the model's to make again.
#[tokio::test(flavor = "multi_thread")]
async fn a_call_cut_off_by_a_crash_is_reported_not_repeated() {
    let mut d = Daemon::start_with(
        [
            FakeTurn::calls(
                "Writing both.",
                &[
                    ("write_file", &json!({ "path": "a.txt", "content": "a" })),
                    ("write_file", &json!({ "path": "b.txt", "content": "b" })),
                ],
            ),
            FakeTurn::text("Done."),
        ],
        developer_may_change_files,
    )
    .await;
    let dir = project();
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer write", "completed").await;
    drop((client, notes));
    d.stop().await;

    // Put back what a crash leaves when it hits during the first write: that
    // call's step started and never finished, the second never started, and
    // neither file was written.
    let (run_id, last_seq) = crash_during_first_call(&d.store()).await;
    crash_session_during_first_call(d.home.path(), &run_id);
    std::fs::remove_file(dir.path().join("a.txt")).unwrap();
    std::fs::remove_file(dir.path().join("b.txt")).unwrap();

    d.fake.push([
        FakeTurn::call(
            "",
            "write_file",
            &json!({ "path": "b.txt", "content": "b" }),
        ),
        FakeTurn::text("I checked a.txt; all done."),
    ]);
    d.restart().await;
    let (client, mut notes) = d.watcher_after(last_seq).await;
    let interrupted = run_detail(&client, 1).await;
    assert_eq!(interrupted.run.status, forge_proto::RunStatus::Interrupted);
    assert_eq!(interrupted.steps[1].status, StepStatus::Unknown);
    // `pixelbots run show` names the cut call in the words the model is told
    // (spec §7.4, §20 criterion 9), then the way on.
    let shown = forge::runs::shown(&interrupted);
    assert_eq!(
        shown[shown.len() - 2..],
        [
            "  ! outcome unknown for step 2: Pixelbots stopped while this was running; \
             check the state before retrying"
                .to_string(),
            "  resume with `pixelbots run resume 1`".to_string(),
        ],
        "{shown:#?}"
    );

    let _: RunSummary = client
        .call(
            method::RUN_RESUME,
            RunParams {
                factory: None,
                run: 1,
            },
        )
        .await
        .unwrap();
    event(&mut notes, "run.completed", "run:1").await;

    assert!(
        !dir.path().join("a.txt").exists(),
        "the cut-off call isn't repeated"
    );
    assert_eq!(
        std::fs::read_to_string(dir.path().join("b.txt")).unwrap(),
        "b"
    );
    let first_write = json!({ "path": "a.txt", "content": "a" });
    assert!(
        resume_note(&d).ends_with(&format!("- `write_file` {first_write}:\n{UNKNOWN_OUTCOME}")),
        "{}",
        resume_note(&d)
    );
    let last = d.fake.requests().pop().unwrap();
    assert_eq!(
        tool_results(&last.messages).last().map(String::as_str),
        Some("Created `b.txt` (1 lines).")
    );
    let resumed = run_detail(&client, 1).await;
    assert_eq!(resumed.run.status, forge_proto::RunStatus::Completed);
    assert_eq!(resumed.run.id, run_id);
}

/// Rewind the run's session as a crash in its first call leaves it: the
/// model's message making both calls, and no result yet.
fn crash_session_during_first_call(home: &Path, run_id: &str) {
    let kept = home
        .join("sessions")
        .join(run_id)
        .join(format!("fake-claude-{run_id}.json"));
    let text = std::fs::read_to_string(&kept).expect("the session as kept");
    let mut session: serde_json::Value = serde_json::from_str(&text).expect("JSON");
    let messages = session["messages"].as_array_mut().expect("its messages");
    let calls = messages
        .iter()
        .position(|m| m["tool_calls"].as_array().is_some_and(|c| !c.is_empty()))
        .expect("the message making the calls");
    messages.truncate(calls + 1);
    std::fs::write(&kept, session.to_string()).expect("rewind the session");
}

/// Rewind run #1 to the moment its first `write_file` step had started:
/// drop everything journaled after it. Returns the run's id and the last
/// event's number.
async fn crash_during_first_call(store: &forge_store::Store) -> (String, i64) {
    store
        .write(0, |tx| {
            let c = tx.conn();
            let run_id: String =
                c.query_row("SELECT id FROM runs WHERE number = 1", [], |r| r.get(0))?;
            let calls_at: i64 = c.query_row(
                "SELECT seq FROM run_messages WHERE run_id = ?1 AND tool_calls IS NOT NULL",
                [&run_id],
                |r| r.get(0),
            )?;
            let first_call: i64 = c.query_row(
                "SELECT MIN(n) FROM run_steps WHERE run_id = ?1 AND kind = 'tool_call'",
                [&run_id],
                |r| r.get(0),
            )?;
            c.execute(
                "DELETE FROM run_messages WHERE run_id = ?1 AND seq > ?2",
                (run_id.as_str(), calls_at),
            )?;
            c.execute(
                "DELETE FROM run_steps WHERE run_id = ?1 AND n > ?2",
                (run_id.as_str(), first_call),
            )?;
            c.execute(
                "UPDATE run_steps SET status = 'started', output = NULL, finished_at = NULL
                 WHERE run_id = ?1 AND n = ?2",
                (run_id.as_str(), first_call),
            )?;
            c.execute("DELETE FROM file_changes WHERE run_id = ?1", [&run_id])?;
            c.execute(
                "UPDATE runs SET status = 'running', finished_at = NULL WHERE id = ?1",
                [&run_id],
            )?;
            let last: i64 = c.query_row("SELECT MAX(seq) FROM events", [], |r| r.get(0))?;
            Ok((run_id, last))
        })
        .await
        .expect("rewind the run")
        .0
}
