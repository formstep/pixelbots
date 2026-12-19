//! A brief a bot proposes (spec §9.3 step 1, ADR 19): only by its own
//! `propose_brief` rule, as a name and a text that wait for you as a
//! proposal while the run goes on. Accepting makes
//! `knowledge/briefs/<name>.md`, uncommitted, only while nothing has its
//! name and only in folders of the factory; rejecting writes nothing; you
//! may replace its text with yours first.

use crate::harness::{
    Daemon, approval_notices, bot_toml, event, git, next_ask, post, resolve, run_to_end,
    tool_results,
};
use forge::Client;
use forge_llm::FakeTurn;
use forge_proto::{
    Actor, ApprovalInfo, ApprovalListParams, ApprovalNotice, ApprovalParams, ApprovalStatus, Ask,
    BriefAsk, CardDetail, DiffKind, GrantScope, ProposalEditParams, ProposalText, RpcError, code,
    method,
};
use serde_json::json;
use std::path::{Path, PathBuf};

const TEXT: &str = "# CSV export\n\nExport the orders as CSV.\n";
const MINE: &str = "# CSV export\n\nExport the orders and the refunds as CSV.\n";
const FILE: &str = "knowledge/briefs/csv-export.md";
const PROPOSED: &str = "Proposed the brief `csv-export`";

fn propose(name: &str, content: &str) -> FakeTurn {
    FakeTurn::call(
        "",
        "propose_brief",
        &json!({ "name": name, "content": content, "reason": "You asked for CSV export." }),
    )
}

/// product-owner's `[permissions.board]`.
fn po_rules(factory: &Path, rules: &str) {
    bot_toml(
        factory,
        "product-owner",
        &format!("[permissions.board]\n{rules}"),
    );
}

/// A daemon whose product-owner may propose briefs, in a factory that's a
/// Git repository with everything committed.
async fn daemon(turns: Vec<FakeTurn>) -> Daemon {
    Daemon::start_with(turns, |f| {
        po_rules(f, "propose_brief = \"ask\"");
        git(f, &["init", "-q"]);
        git(f, &["add", "-A"]);
        git(f, &["commit", "-qm", "factory"]);
    })
    .await
}

fn brief_md(d: &Daemon) -> PathBuf {
    d.factory_path().join(FILE)
}

async fn approvals(client: &Client) -> Vec<ApprovalInfo> {
    client
        .call(
            method::APPROVAL_LIST,
            ApprovalListParams {
                factory: None,
                all: false,
                limit: 100,
            },
        )
        .await
        .expect("approval.list")
}

/// The briefs waiting on you.
async fn waiting(client: &Client) -> Vec<(u64, BriefAsk)> {
    approvals(client)
        .await
        .into_iter()
        .filter_map(|a| match a.ask {
            Ask::Brief(b) => Some((a.id, b)),
            _ => None,
        })
        .collect()
}

/// The one brief waiting on you.
async fn the_brief(client: &Client) -> (u64, BriefAsk) {
    let found = waiting(client).await;
    let [one] = found.as_slice() else {
        panic!("one brief: {found:?}");
    };
    one.clone()
}

async fn shown(client: &Client, id: u64) -> ApprovalInfo {
    client
        .call(method::APPROVAL_GET, ApprovalParams { factory: None, id })
        .await
        .expect("approval.get")
}

async fn text_of(client: &Client, id: u64) -> ProposalText {
    client
        .call(method::PROPOSAL_GET, ApprovalParams { factory: None, id })
        .await
        .expect("proposal.get")
}

async fn edit(client: &Client, id: u64, content: &str) -> Result<ApprovalInfo, RpcError> {
    client
        .call(
            method::PROPOSAL_EDIT,
            ProposalEditParams {
                factory: None,
                id,
                content: content.into(),
            },
        )
        .await
        .map_err(|e| match e {
            forge::ClientError::Rpc(rpc) => rpc,
            other => panic!("the call failed: {other}"),
        })
}

fn refused(e: &RpcError, code: i64, says: &str) {
    assert_eq!(e.code, code, "{}", e.message);
    assert!(e.message.contains(says), "{says}: {}", e.message);
}

/// The diff's lines, as `+ text`: a brief is all new.
fn added(b: &BriefAsk) -> Vec<String> {
    b.diff
        .iter()
        .map(|l| {
            assert_eq!(l.kind, DiffKind::Added, "{l:?}");
            format!("+ {}", l.text)
        })
        .collect()
}

/// What the model was told of each call, in every run, in order.
fn told(d: &Daemon) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    for request in d.fake.requests() {
        for result in tool_results(&request.messages) {
            if !all.contains(&result) {
                all.push(result);
            }
        }
    }
    all
}

fn offered(d: &Daemon, request: usize) -> bool {
    d.fake.requests()[request]
        .tools
        .iter()
        .any(|t| t.name == "propose_brief")
}

/// What was decided of each call of the run `number`: its capability,
/// target, outcome and who decided it.
async fn journal(d: &Daemon, number: u64) -> Vec<(String, String, String, Option<String>)> {
    let number = i64::try_from(number).expect("a run number");
    d.store()
        .read(move |c: &forge_store::Connection| {
            let run = forge_store::runs::by_number(c, number)?.expect("the run");
            forge_store::permission_decisions::for_run(c, &run.id)
        })
        .await
        .expect("the journal")
        .into_iter()
        .map(|d| {
            (
                d.capability.as_str().to_string(),
                d.target,
                d.outcome.as_str().to_string(),
                d.source.map(|s| s.as_str().to_string()),
            )
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bot_proposes_a_brief_only_by_its_own_rule() {
    let no_rule = "No rule lets this bot propose briefs.";
    let never = "This bot may never propose briefs (set in the bot's bot.toml).";
    for (rules, why, by) in [
        (None, no_rule, None),
        (Some("create_card = \"always\""), no_rule, None),
        (
            Some("propose_brief = \"never\""),
            never,
            Some("bot".to_string()),
        ),
    ] {
        let d = Daemon::start_with(
            vec![propose("csv-export", TEXT), FakeTurn::text("Done.")],
            |f| {
                if let Some(rules) = rules {
                    po_rules(f, rules);
                }
            },
        )
        .await;
        let (client, mut notes) = d.watcher().await;
        let run = run_to_end(&client, &mut notes, "@product-owner a brief", "completed").await;
        assert!(!offered(&d, 0), "{rules:?}");
        assert_eq!(told(&d), [why], "called anyway, {rules:?}");
        assert_eq!(
            journal(&d, run.run.number).await,
            [(
                "board.propose_brief".to_string(),
                FILE.to_string(),
                "deny".to_string(),
                by
            )],
            "the rules' decision is journaled, {rules:?}"
        );
        assert!(waiting(&client).await.is_empty());
        assert!(!d.factory_path().join("knowledge").exists());
    }
}

/// A name that's no file's name, a text or a reason that can't be shown,
/// is refused before it's decided, whatever the rule says: nothing of it
/// is journaled as a decision, never a path it names.
#[tokio::test(flavor = "multi_thread")]
async fn a_brief_that_cant_be_proposed_is_refused_before_its_rule_decides() {
    for rule in ["always", "never"] {
        let bad = FakeTurn::call(
            "",
            "propose_brief",
            &json!({ "name": "../../bots/qa/bot", "content": TEXT, "reason": "why" }),
        );
        let empty = FakeTurn::call(
            "",
            "propose_brief",
            &json!({ "name": "csv-export", "content": TEXT, "reason": " " }),
        );
        let turns = vec![bad, empty, FakeTurn::text("Done.")];
        let d = Daemon::start_with(turns, |f| {
            po_rules(f, &format!("propose_brief = \"{rule}\""));
        })
        .await;
        let (client, mut notes) = d.watcher().await;
        let run = run_to_end(&client, &mut notes, "@product-owner a brief", "completed").await;
        assert_eq!(
            told(&d),
            [
                "Nothing was proposed: `name` is the file's name without `.md`, in lowercase \
                 letters, digits and `-`, like `csv-export`.",
                "Nothing was proposed: say why, in `reason`."
            ],
            "{rule}"
        );
        assert_eq!(journal(&d, run.run.number).await, [], "{rule}");
        assert!(waiting(&client).await.is_empty());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_accepted_brief_is_a_new_file_left_uncommitted() {
    let d = daemon(vec![
        propose("csv-export", TEXT),
        FakeTurn::text("Proposed."),
    ])
    .await;
    let (client, mut notes) = d.watcher().await;

    // The run goes on: proposing waits for nothing. Its `ask` rule let it
    // propose, journaled so: the proposal itself is the ask.
    let run = run_to_end(&client, &mut notes, "@product-owner a brief", "completed").await;
    assert!(offered(&d, 0));
    assert_eq!(
        journal(&d, run.run.number).await,
        [(
            "board.propose_brief".to_string(),
            FILE.to_string(),
            "allow".to_string(),
            Some("bot".to_string())
        )]
    );
    let (id, brief) = the_brief(&client).await;
    assert_eq!(
        told(&d),
        [format!(
            "{PROPOSED} (approval {id}). Nothing is written until the person accepts it; go on \
             with your work."
        )]
    );
    assert_eq!(
        (
            brief.bot.as_str(),
            brief.name.as_str(),
            brief.file.as_str(),
            brief.reason.as_str(),
            brief.tainted,
            brief.stale
        ),
        (
            "product-owner",
            "csv-export",
            FILE,
            "You asked for CSV export.",
            false,
            false
        )
    );
    assert_eq!(
        added(&brief),
        ["+ # CSV export", "+ ", "+ Export the orders as CSV."]
    );
    assert!(
        approval_notices(&client, "all")
            .await
            .contains(&ApprovalNotice::Asks {
                id,
                what: "product-owner proposes the brief csv-export".into(),
            })
    );
    assert_eq!(text_of(&client, id).await.content, TEXT);
    assert!(!d.factory_path().join("knowledge").exists(), "nothing yet");

    // Accepted, it's a file in a folder made for it, for you to commit.
    let answered = resolve(&client, id, GrantScope::Once, None).await.unwrap();
    assert_eq!(
        (answered.status, answered.run),
        (ApprovalStatus::Approved, None)
    );
    assert_eq!(std::fs::read_to_string(brief_md(&d)).unwrap(), TEXT);
    assert_eq!(
        git(d.factory_path(), &["status", "--porcelain"]),
        "?? knowledge/"
    );
    let again = resolve(&client, id, GrantScope::Once, None)
        .await
        .unwrap_err();
    refused(&again, code::CONFLICT, "already approved");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_brief_is_accepted_or_rejected_and_your_edit_is_what_is_written() {
    let d = daemon(vec![
        propose("csv-export", TEXT),
        FakeTurn::text("Proposed."),
        propose("pdf-export", TEXT),
        FakeTurn::text("Proposed."),
    ])
    .await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@product-owner a brief", "completed").await;
    let (id, _) = the_brief(&client).await;

    // Only yes or no: a brief keeps no rule and has no command.
    for keep in [GrantScope::Run, GrantScope::Mac, GrantScope::Team] {
        let e = resolve(&client, id, keep, None).await.unwrap_err();
        refused(&e, code::CONFLICT, "answered `once` (accept it) or `deny`");
    }
    let e = resolve(&client, id, GrantScope::Once, Some("rm -rf /"))
        .await
        .unwrap_err();
    refused(&e, code::INVALID_PARAMS, "a brief has no command");
    assert_eq!(shown(&client, id).await.status, ApprovalStatus::Pending);

    // Your text, checked as the bot's was.
    for (bad, says) in [
        ("", "the text is empty"),
        (&MINE.replace("refunds", "re\u{202E}funds"), "U+202E"),
        (&MINE.replace("refunds", "re\rfunds"), "U+000D"),
    ] {
        refused(
            &edit(&client, id, bad).await.unwrap_err(),
            code::INVALID_PARAMS,
            says,
        );
    }
    let edited = edit(&client, id, MINE).await.unwrap();
    let Ask::Brief(b) = &edited.ask else {
        panic!("{edited:?}");
    };
    assert!(added(b).contains(&"+ Export the orders and the refunds as CSV.".to_string()));
    assert_eq!(text_of(&client, id).await.content, MINE);
    resolve(&client, id, GrantScope::Once, None).await.unwrap();
    assert_eq!(std::fs::read_to_string(brief_md(&d)).unwrap(), MINE);

    // Rejected, nothing is written.
    run_to_end(&client, &mut notes, "@product-owner another", "completed").await;
    let (other, _) = the_brief(&client).await;
    let answered = resolve(&client, other, GrantScope::Deny, None)
        .await
        .unwrap();
    assert_eq!(answered.status, ApprovalStatus::Rejected);
    assert!(
        !d.factory_path()
            .join("knowledge/briefs/pdf-export.md")
            .exists()
    );
}

/// A name a brief waits for, or a file has, is refused when it's proposed;
/// a file there by the time you accept it is never written over, unless
/// it's the brief itself.
#[tokio::test(flavor = "multi_thread")]
async fn a_brief_never_writes_over_a_file() {
    let d = daemon(vec![
        propose("csv-export", TEXT),
        FakeTurn::text("Proposed."),
        propose("csv-export", MINE),
        FakeTurn::text("Not proposed."),
    ])
    .await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@product-owner one", "completed").await;
    run_to_end(&client, &mut notes, "@product-owner two", "completed").await;
    let (id, _) = the_brief(&client).await;
    assert!(told(&d).contains(
        &"Nothing was proposed: a brief `csv-export` already waits for the person; propose this \
          one under another name."
            .to_string()
    ));

    // Someone wrote it since: shown stale, and accepting is refused.
    let folder = d.factory_path().join("knowledge/briefs");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(brief_md(&d), "ours").unwrap();
    let Ask::Brief(b) = shown(&client, id).await.ask else {
        panic!("a brief");
    };
    assert!(b.stale);
    let e = resolve(&client, id, GrantScope::Once, None)
        .await
        .unwrap_err();
    refused(
        &e,
        code::CONFLICT,
        "is there now, and Forge won't write over it",
    );
    assert_eq!(std::fs::read_to_string(brief_md(&d)).unwrap(), "ours");
    assert_eq!(shown(&client, id).await.status, ApprovalStatus::Pending);

    // A link of its name is never followed.
    let away = tempfile::tempdir().unwrap();
    std::fs::remove_file(brief_md(&d)).unwrap();
    std::os::unix::fs::symlink(away.path().join("x.md"), brief_md(&d)).unwrap();
    let e = resolve(&client, id, GrantScope::Once, None)
        .await
        .unwrap_err();
    refused(&e, code::CONFLICT, "is there now");
    assert!(!away.path().join("x.md").exists());
    assert_eq!(shown(&client, id).await.status, ApprovalStatus::Pending);

    // A file with its very text is the brief, written before its answer
    // was (forged stopped between them): not stale, and accepting answers.
    std::fs::remove_file(brief_md(&d)).unwrap();
    std::fs::write(brief_md(&d), TEXT).unwrap();
    let Ask::Brief(b) = shown(&client, id).await.ask else {
        panic!("a brief");
    };
    assert!(!b.stale);
    resolve(&client, id, GrantScope::Once, None)
        .await
        .expect("answered");
    assert_eq!(shown(&client, id).await.status, ApprovalStatus::Approved);
    assert_eq!(std::fs::read_to_string(brief_md(&d)).unwrap(), TEXT);
}

/// `knowledge/` and `knowledge/briefs/` are folders of the factory: a link
/// in their place, to a folder outside or inside it, is never written
/// through.
#[tokio::test(flavor = "multi_thread")]
async fn a_brief_is_written_only_in_folders_of_the_factory() {
    let d = daemon(vec![
        propose("csv-export", TEXT),
        FakeTurn::text("Proposed."),
    ])
    .await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@product-owner a brief", "completed").await;
    let (id, _) = the_brief(&client).await;
    let away = tempfile::tempdir().unwrap();
    let knowledge = d.factory_path().join("knowledge");
    let inside = d.factory_path().join("docs");
    std::fs::create_dir(&inside).unwrap();
    for (link, to) in [
        (knowledge.clone(), away.path().to_path_buf()),
        (knowledge.join("briefs"), away.path().to_path_buf()),
        (knowledge.join("briefs"), inside.clone()),
    ] {
        std::fs::create_dir_all(link.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(&to, &link).unwrap();
        let e = resolve(&client, id, GrantScope::Once, None)
            .await
            .unwrap_err();
        refused(&e, code::CONFLICT, "isn't in a folder of the factory");
        assert_eq!(std::fs::read_dir(&to).unwrap().count(), 0, "{link:?}");
        assert_eq!(shown(&client, id).await.status, ApprovalStatus::Pending);
        std::fs::remove_file(&link).unwrap();
    }
    resolve(&client, id, GrantScope::Once, None).await.unwrap();
    assert_eq!(std::fs::read_to_string(brief_md(&d)).unwrap(), TEXT);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_brief_from_a_tainted_run_is_marked() {
    let d = daemon(vec![
        FakeTurn::call("", "create_card", &json!({ "title": "Look" })),
        propose("csv-export", TEXT),
        FakeTurn::text("Proposed."),
    ])
    .await;
    let (client, mut notes) = d.watcher().await;
    let number = post(&client, "all", "@product-owner look").await.runs[0].number;
    let asked = next_ask(&mut notes).await;
    // The run read content from outside before it proposed.
    d.store()
        .write(1, move |tx: &mut forge_store::Tx<'_>| {
            tx.conn()
                .execute(
                    "UPDATE runs SET tainted = 1 WHERE number = ?1",
                    [i64::try_from(number).unwrap()],
                )
                .map_err(forge_store::StoreError::from)
        })
        .await
        .unwrap();
    resolve(&client, asked, GrantScope::Once, None)
        .await
        .unwrap();
    event(&mut notes, "run.completed", &format!("run:{number}")).await;
    let (id, brief) = the_brief(&client).await;
    assert!(brief.tainted);
    let stored = d
        .store()
        .read(move |c| forge_store::proposals::by_approval(c, i64::try_from(id).unwrap()))
        .await
        .unwrap()
        .unwrap();
    assert!(stored.tainted);
    assert_eq!(stored.target_path, FILE);
}

/// Intake (spec §9.3): from your message, product-owner proposes the brief
/// and makes its card in Ready, which starts work while the brief waits.
#[tokio::test(flavor = "multi_thread")]
async fn your_request_s_bot_proposes_a_brief_and_readies_its_card() {
    let d = Daemon::start_with(
        vec![
            propose("csv-export", TEXT),
            FakeTurn::call(
                "",
                "create_ready_card",
                &json!({ "title": "Export CSV", "description": format!("The brief: {FILE}"),
                    "assignee": "developer", "reason": "you asked for it" }),
            ),
            FakeTurn::text("Done."),
            FakeTurn::text("Done."),
        ],
        |f| po_rules(f, "propose_brief = \"always\"\nready_card = \"always\""),
    )
    .await;
    let dir = tempfile::tempdir().expect("a project");
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    let po = post(&client, "all", "@product-owner we need a CSV export")
        .await
        .runs[0]
        .number;
    event(&mut notes, "run.completed", &format!("run:{po}")).await;
    let made: CardDetail = client
        .call(method::CARD_SHOW, json!({ "number": 1 }))
        .await
        .expect("card.show");
    let started = made.card.run.as_ref().expect("it started a run").number;
    event(&mut notes, "run.completed", &format!("run:{started}")).await;
    assert_eq!(
        (&made.card.created_by, &made.card.assignee),
        (
            &Actor::Bot("product-owner".into()),
            &Some(Actor::Bot("developer".into()))
        )
    );
    let (_, brief) = the_brief(&client).await;
    assert_eq!(brief.file, FILE);
    assert!(
        told(&d).iter().any(|t| t.starts_with(PROPOSED)),
        "{:?}",
        told(&d)
    );
}

/// The text is checked again as it's written: a secret the run's project
/// knows by then is never written to the factory, shared through Git.
#[tokio::test(flavor = "multi_thread")]
async fn a_secret_known_by_then_is_never_written() {
    const VALUE: &str = "tok-4f9a2c7e1b";
    let text = format!("{TEXT}Call it with {VALUE}.\n");
    let d = daemon(vec![
        propose("csv-export", &text),
        FakeTurn::text("Proposed."),
    ])
    .await;
    let project = tempfile::tempdir().expect("a project");
    d.link(project.path()).await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@product-owner a brief", "completed").await;
    let (id, _) = the_brief(&client).await;
    std::fs::write(project.path().join(".env"), format!("API_TOKEN={VALUE}\n")).unwrap();
    let e = resolve(&client, id, GrantScope::Once, None)
        .await
        .unwrap_err();
    refused(&e, code::CONFLICT, "looks like a secret");
    assert!(!d.factory_path().join("knowledge").exists());
    assert_eq!(shown(&client, id).await.status, ApprovalStatus::Pending);
}

/// An accept and a reject at once: one wins, and the file is as it says,
/// never written for a brief you rejected.
#[tokio::test(flavor = "multi_thread")]
async fn accepting_and_rejecting_at_once_leave_the_file_as_the_winner_says() {
    const NAMES: [&str; 5] = ["one", "two", "three", "four", "five"];
    let turns: Vec<FakeTurn> = NAMES
        .iter()
        .flat_map(|n| [propose(n, TEXT), FakeTurn::text("Proposed.")])
        .collect();
    let d = daemon(turns).await;
    let (client, mut notes) = d.watcher().await;
    let other = d.client().await;
    // The rejection comes a little later each time, so one lands while
    // the acceptance is writing.
    for (later, name) in (0u64..).zip(NAMES) {
        run_to_end(&client, &mut notes, "@product-owner a brief", "completed").await;
        let (id, _) = the_brief(&client).await;
        let (accepted, rejected) =
            tokio::join!(resolve(&client, id, GrantScope::Once, None), async {
                tokio::time::sleep(std::time::Duration::from_micros(later * 700)).await;
                resolve(&other, id, GrantScope::Deny, None).await
            });
        assert_ne!(
            accepted.is_ok(),
            rejected.is_ok(),
            "{accepted:?} {rejected:?}"
        );
        let refused = accepted.as_ref().err().or(rejected.as_ref().err()).unwrap();
        assert_eq!(refused.code, code::CONFLICT, "{name}");
        let file = d.factory_path().join(format!("knowledge/briefs/{name}.md"));
        assert_eq!(file.exists(), accepted.is_ok(), "{name}");
        assert_eq!(
            shown(&client, id).await.status,
            if accepted.is_ok() {
                ApprovalStatus::Approved
            } else {
                ApprovalStatus::Rejected
            }
        );
    }
}
