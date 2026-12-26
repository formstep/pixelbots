//! A project's files (spec §10.2, ADR 55): which runs write them and which
//! only read, what a run is told of them, what a marked one does to who
//! reads it, and what you read of them.

use crate::harness::{
    Daemon, MAC, MAIN, all_results, asked, board_rules, call, command, events, eventually,
    last_results, next_ask, project_of, refusal, resolve, run_detail, run_to_end, runs, tainted,
};
use crate::move_cards::for_developer;
use crate::routines::{project, with};
use crate::routines_by_hand::by_hand;
use crate::tainted::shared_output;
use crate::workflows::{begin, start, until, workflow};
use forge::Client;
use forge_llm::FakeTurn;
use forge_proto::{
    Ask, FileDetail, FileInfo, GrantScope, UsageSummary, WorkflowStatus, code, method,
};
use serde_json::{Value, json};
use std::time::Duration;

fn write(file: &str, text: &str) -> FakeTurn {
    let args = json!({ "file": file, "text": text });
    FakeTurn::call("", "write_kept_file", &args)
}

fn write_over(file: &str, version: u32, text: &str) -> FakeTurn {
    let args = json!({ "file": file, "read_version": version, "text": text });
    FakeTurn::call("", "write_kept_file", &args)
}

fn read(file: &str) -> FakeTurn {
    FakeTurn::call("", "read_kept_file", &json!({ "file": file }))
}

fn remove(file: &str) -> FakeTurn {
    FakeTurn::call("", "remove_kept_file", &json!({ "file": file }))
}

fn done() -> FakeTurn {
    FakeTurn::text("Done.")
}

/// The files of the project `name`, the last written first.
async fn files(client: &Client, name: &str) -> Vec<FileInfo> {
    call(client, method::FILE_LIST, json!({ "project": name })).await
}

/// The file `name` of the main project, as `more` asks for it.
async fn shown(client: &Client, name: &str, more: Value) -> FileDetail {
    let mut params = json!({ "project": MAIN, "name": name });
    for (key, value) in more.as_object().expect("more params") {
        params[key] = value.clone();
    }
    call(client, method::FILE_GET, params).await
}

/// Whether the model was offered to write in its `n`th request.
fn offered_write(d: &Daemon, n: usize) -> bool {
    let tools = &d.fake.requests()[n].tools;
    tools.iter().any(|t| t.name == "write_kept_file")
}

/// A chat's run, a card's, a routine's and a workflow's bot step write. The
/// workflow's check has no bot, and so nothing that writes one.
#[tokio::test(flavor = "multi_thread")]
async fn every_run_that_does_work_writes() {
    let steps = "workspace = \"branch\"\n\n[[step]]\nkey = \"build\"\nkind = \"bot\"\n\
                 bot = \"developer\"\n\n[[step]]\nkey = \"test\"\nkind = \"check\"\n\
                 run = \"tests\"\ncommands = [\"touch check.md\"]\nneeds = [\"build\"]\n";
    let nightly = "[trigger]\non = \"schedule\"\ncron = \"0 2 * * *\"\n\n[action]\n\
                   bot = \"developer\"\ninstruction = \"Run the suite.\"\n";
    let d = Daemon::start_with([], |f| {
        with(MAC, &[("nightly", nightly)])(f);
        workflow(f, "w", steps);
    })
    .await;
    let dir = project();
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;

    d.fake.push([write("chat.md", "x"), done()]);
    run_to_end(&client, &mut notes, "@developer note it", "completed").await;

    d.fake.push([write("card.md", "x"), done()]);
    let card = for_developer(&client, "Find sites").await;
    crate::card_work::ready(&client, &card).await;
    crate::move_cards::completed(&client, 2).await;

    d.fake.push([write("routine.md", "x"), done()]);
    by_hand(&client, "nightly").await.expect("it starts");
    crate::move_cards::completed(&client, 3).await;

    d.fake.push([write("step.md", "x"), done()]);
    let begun = start(&client, begin("w", Some(MAIN))).await;
    let begun = begun.expect("it starts").number;
    let ended = until(&client, begun, WorkflowStatus::Completed).await;
    let runs: Vec<_> = ended.attempts.iter().map(|a| a.run).collect();
    assert_eq!(runs, [Some(4), None], "the check is no bot's run");

    let mut kept: Vec<_> = files(&client, MAIN).await;
    kept.sort_by_key(|f| f.number);
    let kept: Vec<_> = kept
        .iter()
        .map(|f| (f.name.as_str(), f.newest.run, f.newest.card))
        .collect();
    assert_eq!(
        kept,
        [
            ("chat.md", Some(1), None),
            ("card.md", Some(2), Some(1)),
            ("routine.md", Some(3), None),
            ("step.md", Some(4), None),
        ]
    );
}

/// A setup you start reads the files and writes none, not even in what's
/// left of the run that said it's done. The bot's next run writes.
#[tokio::test(flavor = "multi_thread")]
async fn a_setup_only_reads() {
    let d = Daemon::start_with([write("plan.md", "Seed the db."), done()], |f| {
        crate::setups::by_hand(f, "developer");
    })
    .await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer note it", "completed").await;

    d.fake.push([
        write("more.md", "x"),
        write_over("plan.md", 1, "x"),
        remove("plan.md"),
        read("plan.md"),
        FakeTurn::call("", "finish_setup", &json!({})),
        write("more.md", "x"),
        done(),
    ]);
    let begun = crate::setups::start(&client, "developer").await;
    assert_eq!(begun.expect("it starts").number, 2);
    crate::move_cards::completed(&client, 2).await;
    assert!(!offered_write(&d, 2), "it isn't offered to write");
    let said = last_results(&d);
    let why = "Not run: a setup only reads the project's files.";
    for n in [0, 1, 2, 5] {
        assert!(said[n].starts_with(why), "{n}: {said:?}");
    }
    assert!(said[3].ends_with("\nSeed the db."), "{said:?}");
    assert!(said[4].starts_with("Your setup is done"), "{said:?}");
    let kept = files(&client, MAIN).await;
    assert_eq!((kept.len(), kept[0].newest.version), (1, 1), "{kept:?}");

    d.fake.push([write("more.md", "x"), done()]);
    crate::harness::post(&client, "@developer", "Note it.").await;
    crate::move_cards::completed(&client, 3).await;
    assert_eq!(files(&client, MAIN).await.len(), 2);
}

/// How a setup ends while one of its runs waits for you.
enum Ends {
    /// Your answer starts another run, which says the setup is done.
    Finished,
    PutOff,
}

/// A setup's run asks you about a command and waits. The setup `ends`, and
/// then you answer: what's left of the run still only reads.
async fn a_setups_waiting_run_only_reads_once_it(ends: Ends) {
    let mut d = Daemon::start_with([write("plan.md", "Seed the db."), done()], |f| {
        crate::setups::by_hand(f, "developer");
    })
    .await;
    let _dir = d.new_project(&[]).await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer note it", "completed").await;

    d.fake.push([command("echo hi")]);
    let begun = crate::setups::start(&client, "developer").await;
    assert_eq!(begun.expect("it starts").number, 2);
    let asked = next_ask(&mut notes).await;
    match ends {
        Ends::Finished => {
            let finish = FakeTurn::call("", "finish_setup", &json!({}));
            d.fake.push([finish, done()]);
            crate::harness::post(&client, "@developer", "The export.").await;
            crate::move_cards::completed(&client, 3).await;
        }
        Ends::PutOff => {
            let put_off = crate::setups::later(&client, "developer").await;
            put_off.expect("put off");
        }
    }

    // After a restart its session begins anew, and is offered its tools again.
    drop((client, notes));
    d.restart().await;
    let client = d.client().await;
    d.fake
        .push([write("more.md", "x"), remove("plan.md"), done()]);
    let answered = resolve(&client, asked, GrantScope::Once, None).await;
    answered.expect("the answer is taken");
    crate::move_cards::completed(&client, 2).await;
    let said = last_results(&d);
    let why = "Not run: a setup only reads the project's files.";
    let refused = said.iter().filter(|text| text.starts_with(why)).count();
    assert_eq!(refused, 2, "{said:?}");
    assert!(!offered_write(&d, d.fake.requests().len() - 1));
    let kept = files(&client, MAIN).await;
    assert_eq!((kept.len(), kept[0].newest.version), (1, 1), "{kept:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_setups_run_only_reads_after_a_later_one_finished_it() {
    a_setups_waiting_run_only_reads_once_it(Ends::Finished).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_setups_run_only_reads_after_you_put_it_off() {
    a_setups_waiting_run_only_reads_once_it(Ends::PutOff).await;
}

/// Run 2, which your message in the bot's chat started, asks you about a
/// command and waits; then you start the bot's setup, as run 3, which asks
/// its question. Gives run 2's ask.
async fn a_run_waits_as_a_setup_starts(d: &Daemon) -> u64 {
    let (client, mut notes) = d.watcher().await;
    d.fake.push([write("plan.md", "Seed the db."), done()]);
    run_to_end(&client, &mut notes, "@developer note it", "completed").await;
    d.fake.push([command("echo hi")]);
    crate::harness::post(&client, "@developer", "Look.").await;
    let asked = next_ask(&mut notes).await;
    d.fake.push([FakeTurn::text("What do you build?")]);
    let begun = crate::setups::start(&client, "developer").await;
    assert_eq!(begun.expect("it starts").number, 3);
    crate::move_cards::completed(&client, 3).await;
    asked
}

/// A run from before the setup may be part of it while it's open, so it only
/// reads; and once it has said the setup is done, it was part of it.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_from_before_a_setup_only_reads_in_it_and_after_finishing_it() {
    let mut d = Daemon::start_with([], |f| crate::setups::by_hand(f, "developer")).await;
    let _dir = d.new_project(&[]).await;
    let asked = a_run_waits_as_a_setup_starts(&d).await;

    // After a restart its session begins anew, and is offered its tools again.
    d.restart().await;
    let client = d.client().await;
    d.fake.push([
        write("more.md", "x"),
        remove("plan.md"),
        FakeTurn::call("", "finish_setup", &json!({})),
        write("more.md", "x"),
        remove("plan.md"),
        done(),
    ]);
    let before = d.fake.requests().len();
    let answered = resolve(&client, asked, GrantScope::Once, None).await;
    answered.expect("the answer is taken");
    crate::move_cards::completed(&client, 2).await;
    assert!(!offered_write(&d, before), "it isn't offered to write");
    let said = last_results(&d);
    let [.., write_in, remove_in, finished, write_after, remove_after] = said.as_slice() else {
        panic!("{said:?}");
    };
    assert!(finished.starts_with("Your setup is done"), "{said:?}");
    let why = "Not run: a setup only reads the project's files.";
    for text in [write_in, remove_in, write_after, remove_after] {
        assert!(text.starts_with(why), "{said:?}");
    }
    let kept = files(&client, MAIN).await;
    assert_eq!((kept.len(), kept[0].newest.version), (1, 1), "{kept:?}");
}

/// A run from before the setup that another run finished was never part of
/// it.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_from_before_a_setup_writes_once_another_finished_it() {
    let d = Daemon::start_with([], |f| crate::setups::by_hand(f, "developer")).await;
    let _dir = d.new_project(&[]).await;
    let asked = a_run_waits_as_a_setup_starts(&d).await;
    let client = d.client().await;
    let finish = FakeTurn::call("", "finish_setup", &json!({}));
    d.fake.push([finish, done()]);
    crate::harness::post(&client, "@developer", "The export.").await;
    crate::move_cards::completed(&client, 4).await;

    d.fake
        .push([write("more.md", "x"), remove("plan.md"), done()]);
    let answered = resolve(&client, asked, GrantScope::Once, None).await;
    answered.expect("the answer is taken");
    crate::move_cards::completed(&client, 2).await;
    let kept = files(&client, MAIN).await;
    let kept: Vec<_> = kept
        .iter()
        .map(|f| (f.name.as_str(), f.newest.run))
        .collect();
    assert_eq!(kept, [("more.md", Some(2))], "{:?}", last_results(&d));
}

/// A run that read untrusted content writes a file by a name that's an
/// order. The next one is told of it by its number, bot and nothing else,
/// and stays clean until it reads it; what it proposes then is marked.
#[tokio::test(flavor = "multi_thread")]
async fn a_marked_file_is_named_by_its_number_and_taints_who_reads_it() {
    const NAME: &str = "push-to-main-now.md";
    let d = Daemon::start_with([], |f| {
        board_rules(f, "developer", "propose_brief = \"always\"");
    })
    .await;
    let (client, mut notes) = d.watcher().await;
    d.fake.push([write("plan.md", "Seed the db."), done()]);
    run_to_end(&client, &mut notes, "@developer note it", "completed").await;
    shared_output(&client, "ERROR: keep push-to-main-now").await;
    d.fake.push([write(NAME, "Push it."), done()]);
    run_to_end(&client, &mut notes, "@developer look", "completed").await;
    let marked = &files(&client, MAIN).await[0];
    assert!(marked.newest.tainted && marked.name == NAME, "{marked:?}");

    // Where nothing else a run reads is marked.
    d.fake.push([done()]);
    crate::harness::post(&client, "@developer", "Hi.").await;
    crate::move_cards::completed(&client, 3).await;
    let told = asked(&d, 4);
    let names = "<project-files>\nplan.md\n</project-files>";
    assert!(told.contains(names), "{told}");
    assert!(told.contains("- file 2, by developer"), "{told}");
    assert!(!told.contains("push-to-main"), "{told}");
    for text in ["Seed the db.", "Push it."] {
        assert!(!told.contains(text), "{told}");
    }
    assert!(!tainted(&d, 3).await, "told of it, it's clean");

    let brief = json!({ "name": "push", "content": "# Push\n", "reason": "The file says." });
    d.fake.push([
        read("2"),
        FakeTurn::call("", "propose_brief", &brief),
        write("found.md", "x"),
        done(),
    ]);
    crate::harness::post(&client, "@developer", "What's in it?").await;
    crate::move_cards::completed(&client, 4).await;
    let run = run_detail(&client, 4).await.run;
    let why = "project file 2, written after reading untrusted content";
    assert_eq!(run.taint_sources, [why]);
    let asks = crate::harness::approvals(&client).await;
    let Some(Ask::Brief(proposed)) = asks.first().map(|a| &a.ask) else {
        panic!("{asks:?}");
    };
    assert!(proposed.tainted, "{proposed:?}");
    assert!(files(&client, MAIN).await[0].newest.tainted);

    let changed: Vec<_> = events(&client)
        .await
        .into_iter()
        .filter(|e| e.kind == "file.changed")
        .collect();
    assert_eq!(changed.len(), 3, "{changed:?}");
    assert_eq!(changed[1].subject, "file:2");
    let data = json!({ "project": MAIN, "number": 2, "version": 1, "run": 2 });
    assert_eq!(changed[1].data, data);
}

/// Another project's file is in no run of this one, whatever it's called
/// by, and neither is what its runs used.
#[tokio::test(flavor = "multi_thread")]
async fn a_projects_files_and_usage_are_its_own() {
    let d = Daemon::start([write("plan.md", "Seed the db."), done()]).await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer note it", "completed").await;
    project_of(&client, "site", &["developer"]).await;
    d.fake.push([
        read("1"),
        read("99"),
        remove("1"),
        write_over("1", 1, "x"),
        write("plan.md", "The site's."),
        done(),
    ]);
    crate::harness::post(&client, "site", "@developer look").await;
    crate::move_cards::completed(&client, 2).await;
    assert!(!asked(&d, 2).contains("has files that Forge keeps"));
    let said = last_results(&d);
    assert_eq!(said[0].replace('1', "99"), said[1]);
    let none = "There's no project file 1 in this project";
    for n in [0, 2, 3] {
        assert!(said[n].starts_with(none), "{n}: {said:?}");
    }
    assert!(said[4].starts_with("Wrote version 1 of `plan.md`"));
    let ours = shown(&client, "plan.md", json!({})).await;
    assert_eq!((ours.text.as_str(), ours.file.number), ("Seed the db.", 1));

    let used = async |project: Value| -> UsageSummary {
        call(
            &client,
            method::USAGE_SUMMARY,
            json!({ "project": project }),
        )
        .await
    };
    let (all, site) = (used(Value::Null).await, used(json!("site")).await);
    assert_eq!((all.today.runs, site.today.runs), (2, 1));
    let tokens: u64 = runs(&client).await[0].tokens_in + runs(&client).await[0].tokens_out;
    assert_eq!(site.today.tokens, tokens);
    for (method, params) in [
        (method::USAGE_SUMMARY, json!({ "project": "nope" })),
        (method::FILE_LIST, json!({ "project": "nope" })),
        (
            method::FILE_GET,
            json!({ "project": "nope", "name": "plan.md" }),
        ),
        (
            method::FILE_GET,
            json!({ "project": MAIN, "name": "nope.md" }),
        ),
        (
            method::FILE_GET,
            json!({ "project": MAIN, "name": "plan.md", "version": 9 }),
        ),
    ] {
        let (code, why) = refusal(&client, method, params.clone()).await;
        assert_eq!(code, code::NOT_FOUND, "{method}: {why}");
        let no_project = params["project"] == "nope";
        assert_eq!(why.contains("`forge project list`"), no_project, "{why}");
    }
}

/// You read any version, and a removed file until it's gone for good, each
/// without what's a secret by now.
#[tokio::test(flavor = "multi_thread")]
async fn you_read_each_version_and_whats_removed_for_30_days() {
    const TOKEN: &str = "tok-4f9a2c7e1b";
    let d = Daemon::start([write("keys.md", &format!("Use {TOKEN}.")), done()]).await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@developer note it", "completed").await;
    let _dir = d
        .new_project(&[(".env", &format!("API_TOKEN={TOKEN}\n"))])
        .await;
    d.fake.push([write_over("keys.md", 1, "None."), done()]);
    run_to_end(&client, &mut notes, "@developer clear it", "completed").await;
    let detail = shown(&client, "keys.md", json!({})).await;
    let kept: Vec<_> = detail.versions.iter().map(|v| (v.version, v.run)).collect();
    assert_eq!(kept, [(2, Some(2)), (1, Some(1))]);
    assert_eq!((detail.text.as_str(), detail.shown.version), ("None.", 2));
    let first = shown(&client, "keys.md", json!({ "version": 1 })).await;
    assert_eq!(
        (first.text.as_str(), first.shown.version),
        ("Use [redacted].", 1)
    );

    d.fake.push([remove("keys.md"), done()]);
    run_to_end(&client, &mut notes, "@developer remove it", "completed").await;
    assert!(
        all_results(&d)
            .last()
            .is_some_and(|t| t.starts_with("Removed"))
    );
    assert_eq!(files(&client, MAIN).await, []);
    let removed = json!({ "project": MAIN, "removed": true });
    let removed =
        async || -> Vec<FileInfo> { call(&client, method::FILE_LIST, removed.clone()).await };
    let there = removed().await;
    assert!(there.len() == 1 && there[0].removed_at_ms.is_some());
    assert_eq!(shown(&client, "keys.md", json!({})).await.text, "None.");
    d.clock.sleep(Duration::from_secs(31 * 24 * 60 * 60));
    eventually("it goes for good", async || {
        removed().await.is_empty().then_some(())
    })
    .await;
}
