//! A glossary term or a decision record a bot proposes (spec §5.4, ADR 24):
//! only by its own rule, waiting for you as a proposal while the run goes
//! on. Accepting a term writes its row into `knowledge/GLOSSARY.md` as the
//! file is then, so terms proposed one after another don't stale each
//! other; accepting a decision makes `knowledge/adr/<number>-<name>.md`,
//! numbered then. Rejecting writes nothing; you may edit what's written
//! first.

use crate::harness::{Daemon, bot_toml, git, resolve, run_to_end, tool_results};
use forge::Client;
use forge_core::glossary::avoid_list;
use forge_llm::FakeTurn;
use forge_proto::{
    ApprovalInfo, ApprovalListParams, ApprovalParams, ApprovalStatus, Ask, DecisionAsk, DiffKind,
    GrantScope, ProposalEditParams, RpcError, TermAsk, code, method,
};
use serde_json::json;
use std::path::Path;

const GLOSSARY: &str = "knowledge/GLOSSARY.md";
const ADR: &str = "# Store events in SQLite\n\nOne file, one writer.\n";

fn term(term: &str, meaning: &str, avoid: &[&str]) -> FakeTurn {
    FakeTurn::call(
        "",
        "propose_glossary_term",
        &json!({ "term": term, "meaning": meaning, "avoid": avoid, "reason": "You said so." }),
    )
}

fn adr(name: &str, content: &str) -> FakeTurn {
    FakeTurn::call(
        "",
        "propose_adr",
        &json!({ "name": name, "content": content, "reason": "We decided it." }),
    )
}

fn po_rules(factory: &Path, rules: &str) {
    bot_toml(
        factory,
        "product-owner",
        &format!("[permissions.board]\n{rules}"),
    );
}

/// A daemon whose product-owner may propose terms and decisions, in a
/// factory that's a Git repository with everything committed.
async fn daemon(turns: Vec<FakeTurn>, files: &[(&str, &str)]) -> Daemon {
    let files: Vec<(String, String)> = files
        .iter()
        .map(|(p, t)| ((*p).to_string(), (*t).to_string()))
        .collect();
    Daemon::start_with(turns, move |f| {
        po_rules(
            f,
            "propose_glossary_term = \"ask\"\npropose_adr = \"always\"",
        );
        for (path, text) in &files {
            forge_testkit::write(f, path, text);
        }
        git(f, &["init", "-q"]);
        git(f, &["add", "-A"]);
        git(f, &["commit", "-qm", "factory"]);
    })
    .await
}

fn glossary(d: &Daemon) -> String {
    std::fs::read_to_string(d.factory_path().join(GLOSSARY)).unwrap_or_default()
}

fn adr_files(d: &Daemon) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(d.factory_path().join("knowledge/adr"))
        .map(|r| {
            r.filter_map(Result::ok)
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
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

async fn terms(client: &Client) -> Vec<(u64, TermAsk)> {
    approvals(client)
        .await
        .into_iter()
        .filter_map(|a| match a.ask {
            Ask::Term(t) => Some((a.id, t)),
            _ => None,
        })
        .collect()
}

async fn decisions(client: &Client) -> Vec<(u64, DecisionAsk)> {
    approvals(client)
        .await
        .into_iter()
        .filter_map(|a| match a.ask {
            Ask::Decision(d) => Some((a.id, d)),
            _ => None,
        })
        .collect()
}

async fn shown(client: &Client, id: u64) -> ApprovalInfo {
    client
        .call(method::APPROVAL_GET, ApprovalParams { factory: None, id })
        .await
        .expect("approval.get")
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

fn offered(d: &Daemon, tool: &str) -> bool {
    d.fake.requests()[0].tools.iter().any(|t| t.name == tool)
}

/// The avoid list the wording check would read, as `word → term`.
fn avoided(text: &str) -> Vec<String> {
    avoid_list(text)
        .expect("the glossary reads")
        .into_iter()
        .map(|a| format!("{} → {}", a.word, a.term))
        .collect()
}

/// With no rule of its own, or a `never`, a bot is offered neither tool,
/// and a call of one is refused: nothing waits and nothing is written.
#[tokio::test(flavor = "multi_thread")]
async fn a_bot_proposes_terms_and_decisions_only_by_its_own_rules() {
    for (rules, said) in [
        (
            None,
            [
                "No rule lets this bot propose glossary terms.",
                "No rule lets this bot propose decision records.",
            ],
        ),
        (
            Some("propose_brief = \"always\""),
            [
                "No rule lets this bot propose glossary terms.",
                "No rule lets this bot propose decision records.",
            ],
        ),
        (
            Some("propose_glossary_term = \"never\"\npropose_adr = \"never\""),
            [
                "This bot may never propose glossary terms (set in the bot's bot.toml).",
                "This bot may never propose decision records (set in the bot's bot.toml).",
            ],
        ),
    ] {
        let turns = vec![
            term("Order", "What a customer buys.", &[]),
            adr("x", ADR),
            FakeTurn::text("Done."),
        ];
        let d = Daemon::start_with(turns, |f| {
            if let Some(rules) = rules {
                po_rules(f, rules);
            }
        })
        .await;
        let (client, mut notes) = d.watcher().await;
        run_to_end(
            &client,
            &mut notes,
            "@product-owner write it down",
            "completed",
        )
        .await;
        assert!(!offered(&d, "propose_glossary_term"), "{rules:?}");
        assert!(!offered(&d, "propose_adr"), "{rules:?}");
        assert_eq!(told(&d), said, "{rules:?}");
        assert!(approvals(&client).await.is_empty(), "{rules:?}");
        assert!(!d.factory_path().join("knowledge").exists(), "{rules:?}");
    }
}

/// Terms proposed one after another each wait, and each is written into
/// the glossary as it is when it's accepted, in whatever order: neither
/// stales the other. A term already waiting, whatever its case, isn't
/// proposed again.
#[tokio::test(flavor = "multi_thread")]
async fn terms_proposed_together_are_each_written_into_the_glossary_as_it_is() {
    const START: &str = "# Glossary\n\n| Term | Meaning | Avoid | In code |\n|---|---|---|---|\n| Card | A unit of work. | ticket | `Card` |\n";
    let d = daemon(
        vec![
            term("Order", "What a customer buys.", &["purchase"]),
            term("Refund", "Money given back.", &["chargeback"]),
            term("order", "Something else.", &[]),
            FakeTurn::text("Proposed."),
        ],
        &[(GLOSSARY, START)],
    )
    .await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@product-owner the words", "completed").await;
    let waiting = terms(&client).await;
    let [(order, o), (refund, r)] = waiting.as_slice() else {
        panic!("two terms: {waiting:?}");
    };
    assert!(told(&d).iter().any(|t| t
        == "Nothing was proposed: the term `order` already waits for the person; it can be \
            proposed again once they answer it."));
    assert_eq!(
        (o.term.as_str(), o.avoid.as_slice(), o.file.as_str()),
        ("Order", ["purchase".to_string()].as_slice(), GLOSSARY)
    );
    let row = |t: &TermAsk| -> Vec<String> {
        t.diff
            .iter()
            .filter(|l| l.kind == DiffKind::Added)
            .map(|l| l.text.clone())
            .collect()
    };
    let shown_o = shown(&client, *order).await;
    let Ask::Term(o) = &shown_o.ask else {
        panic!("{shown_o:?}");
    };
    assert_eq!(row(o), ["| Order | What a customer buys. | purchase |  |"]);
    assert!(!o.stale);
    assert_eq!(glossary(&d), START, "nothing yet");

    // The second first: the first's row still goes in after it.
    resolve(&client, *refund, GrantScope::Once, None)
        .await
        .unwrap();
    let Ask::Term(o) = shown(&client, *order).await.ask else {
        panic!("a term");
    };
    assert!(!o.stale, "the other term doesn't stale it");
    resolve(&client, *order, GrantScope::Once, None)
        .await
        .unwrap();
    assert_eq!(
        glossary(&d),
        START.replace(
            "| `Card` |\n",
            "| `Card` |\n| Refund | Money given back. | chargeback |  |\n| Order | What a customer buys. | purchase |  |\n"
        )
    );
    assert_eq!(
        avoided(&glossary(&d)),
        ["ticket → Card", "chargeback → Refund", "purchase → Order"]
    );
    assert_eq!(r.term, "Refund");
    assert_eq!(
        git(d.factory_path(), &["status", "--porcelain"]),
        "M knowledge/GLOSSARY.md"
    );
}

/// A term's meaning is yours to edit, checked as the bot's was; the row
/// is checked again against the glossary as it is when you accept it, and
/// one it can't take is shown stale and never written. A glossary with the
/// row already was written before its answer was: accepting answers it.
#[tokio::test(flavor = "multi_thread")]
async fn a_term_is_edited_and_checked_again_as_it_is_written() {
    let d = daemon(
        vec![
            term("Order", "What a customer buys.", &["purchase"]),
            FakeTurn::text("Proposed."),
        ],
        &[],
    )
    .await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@product-owner the words", "completed").await;
    let [(id, _)] = terms(&client).await.try_into().expect("one term");

    for (bad, says) in [
        ("", "the meaning is empty"),
        ("a\nb", "holds '\\n'"),
        ("C:\\orders", "holds a `\\`"),
        ("x\u{202E}y", "wouldn't see"),
    ] {
        refused(
            &edit(&client, id, bad).await.unwrap_err(),
            code::INVALID_PARAMS,
            says,
        );
    }
    let edited = edit(&client, id, "What a customer orders.").await.unwrap();
    let Ask::Term(t) = &edited.ask else {
        panic!("{edited:?}");
    };
    assert!(
        t.diff
            .iter()
            .any(|l| l.text.contains("What a customer orders."))
    );

    // Someone made the term a word to avoid meanwhile: stale, refused.
    let theirs = "| Term | Meaning | Avoid |\n|---|---|---|\n| Sale | A sale. | order |\n";
    forge_testkit::write(d.factory_path(), GLOSSARY, theirs);
    let Ask::Term(t) = shown(&client, id).await.ask else {
        panic!("a term");
    };
    assert!(t.stale);
    let e = resolve(&client, id, GrantScope::Once, None)
        .await
        .unwrap_err();
    refused(&e, code::CONFLICT, "the glossary can't take the row now");
    assert_eq!(glossary(&d), theirs);
    assert_eq!(shown(&client, id).await.status, ApprovalStatus::Pending);

    // A glossary with its row is it, written before the answer was.
    let written = "| Term | Meaning | Avoid |\n|---|---|---|\n| Order | What a customer orders. | purchase |\n";
    forge_testkit::write(d.factory_path(), GLOSSARY, written);
    resolve(&client, id, GrantScope::Once, None).await.unwrap();
    assert_eq!(glossary(&d), written);
    assert_eq!(shown(&client, id).await.status, ApprovalStatus::Approved);
}

/// A glossary that's a link is never read or written through, and a
/// secret the run's project knows by the time you accept is never written.
#[tokio::test(flavor = "multi_thread")]
async fn a_term_is_written_only_into_the_factory_s_own_glossary() {
    const VALUE: &str = "tok-4f9a2c7e1b";
    let d = daemon(
        vec![
            term("Token", &format!("Like {VALUE}."), &[]),
            term("Order", "What a customer buys.", &[]),
            FakeTurn::text("Proposed."),
        ],
        &[],
    )
    .await;
    let project = tempfile::tempdir().expect("a project");
    d.link(project.path()).await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@product-owner the words", "completed").await;
    let [(token, _), (order, _)] = terms(&client).await.try_into().expect("two terms");
    std::fs::write(project.path().join(".env"), format!("API_TOKEN={VALUE}\n")).unwrap();
    let e = resolve(&client, token, GrantScope::Once, None)
        .await
        .unwrap_err();
    refused(&e, code::CONFLICT, "looks like a secret");
    assert!(!d.factory_path().join(GLOSSARY).exists());

    let away = tempfile::tempdir().unwrap();
    std::fs::write(away.path().join("g.md"), "# Theirs\n").unwrap();
    std::fs::create_dir_all(d.factory_path().join("knowledge")).unwrap();
    std::os::unix::fs::symlink(away.path().join("g.md"), d.factory_path().join(GLOSSARY)).unwrap();
    let e = resolve(&client, order, GrantScope::Once, None)
        .await
        .unwrap_err();
    refused(&e, code::CONFLICT, "a link");
    assert_eq!(
        std::fs::read_to_string(away.path().join("g.md")).unwrap(),
        "# Theirs\n"
    );
    std::fs::remove_file(d.factory_path().join(GLOSSARY)).unwrap();
    resolve(&client, order, GrantScope::Once, None)
        .await
        .unwrap();
    assert!(glossary(&d).contains("| Order | What a customer buys. |  |"));
}

/// Decisions proposed one after another are each numbered when they're
/// accepted, one after the highest then: approval.get says the number it
/// would get now. A name a decision has is refused when it's proposed.
#[tokio::test(flavor = "multi_thread")]
async fn decisions_are_numbered_as_they_are_accepted() {
    let d = daemon(
        vec![
            adr("store-events", ADR),
            adr("one-writer", ADR),
            adr("first", ADR),
            adr("store-events", "# Again\n"),
            FakeTurn::text("Proposed."),
        ],
        &[("knowledge/adr/0001-first.md", "# First\n")],
    )
    .await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@product-owner decide", "completed").await;
    assert!(told(&d).iter().any(|t| t
        == "Nothing was proposed: a decision `first` is there already \
            (knowledge/adr/0001-first.md); propose it under another name."));
    assert!(told(&d).iter().any(|t| t
        == "Nothing was proposed: a decision `store-events` already waits for the person; \
            propose this one under another name."));
    let found = decisions(&client).await;
    let [(events, e), (writer, _)] = found.as_slice() else {
        panic!("two decisions: {found:?}");
    };
    assert_eq!(
        e.file, "knowledge/adr/0002-store-events.md",
        "as it would be now"
    );
    let Ask::Decision(e) = shown(&client, *events).await.ask else {
        panic!("a decision");
    };
    assert_eq!(e.file, "knowledge/adr/0002-store-events.md");
    assert_eq!(e.diff.len(), 3);

    resolve(&client, *writer, GrantScope::Once, None)
        .await
        .unwrap();
    let Ask::Decision(e) = shown(&client, *events).await.ask else {
        panic!("a decision");
    };
    assert_eq!(
        e.file, "knowledge/adr/0003-store-events.md",
        "renumbered, not stale"
    );
    assert!(!e.stale);
    resolve(&client, *events, GrantScope::Once, None)
        .await
        .unwrap();
    assert_eq!(
        adr_files(&d),
        [
            "0001-first.md",
            "0002-one-writer.md",
            "0003-store-events.md"
        ]
    );
    let Ask::Decision(e) = shown(&client, *events).await.ask else {
        panic!("a decision");
    };
    assert_eq!(
        e.file, "knowledge/adr/0003-store-events.md",
        "the file it made"
    );
    assert_eq!(
        std::fs::read_to_string(d.factory_path().join("knowledge/adr/0003-store-events.md"))
            .unwrap(),
        ADR
    );
}

/// A decision of its name made since is never written over or made twice:
/// with its very text it was written before its answer was, and
/// accepting answers it; with another, it's stale and refused.
#[tokio::test(flavor = "multi_thread")]
async fn a_decision_is_never_made_twice() {
    let d = daemon(
        vec![adr("store-events", ADR), FakeTurn::text("Proposed.")],
        &[],
    )
    .await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@product-owner decide", "completed").await;
    let [(id, _)] = decisions(&client).await.try_into().expect("one decision");
    let theirs = d.factory_path().join("knowledge/adr/0007-store-events.md");
    forge_testkit::write(
        d.factory_path(),
        "knowledge/adr/0007-store-events.md",
        "ours",
    );
    let Ask::Decision(e) = shown(&client, id).await.ask else {
        panic!("a decision");
    };
    assert!(e.stale);
    let e = resolve(&client, id, GrantScope::Once, None)
        .await
        .unwrap_err();
    refused(&e, code::CONFLICT, "Forge won't make another");
    std::fs::write(&theirs, ADR).unwrap();
    resolve(&client, id, GrantScope::Once, None).await.unwrap();
    assert_eq!(adr_files(&d), ["0007-store-events.md"]);
    assert_eq!(shown(&client, id).await.status, ApprovalStatus::Approved);
}

/// `knowledge/` and `knowledge/adr/` are folders of the factory: a link in
/// their place is never written through.
#[tokio::test(flavor = "multi_thread")]
async fn a_decision_is_made_only_in_folders_of_the_factory() {
    let d = daemon(
        vec![adr("store-events", ADR), FakeTurn::text("Proposed.")],
        &[],
    )
    .await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@product-owner decide", "completed").await;
    let [(id, _)] = decisions(&client).await.try_into().expect("one decision");
    let away = tempfile::tempdir().unwrap();
    let knowledge = d.factory_path().join("knowledge");
    for link in [knowledge.clone(), knowledge.join("adr")] {
        std::fs::create_dir_all(link.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(away.path(), &link).unwrap();
        let e = resolve(&client, id, GrantScope::Once, None)
            .await
            .unwrap_err();
        assert_eq!(e.code, code::CONFLICT, "{}", e.message);
        assert_eq!(
            std::fs::read_dir(away.path()).unwrap().count(),
            0,
            "{link:?}"
        );
        assert_eq!(shown(&client, id).await.status, ApprovalStatus::Pending);
        std::fs::remove_file(&link).unwrap();
    }
    resolve(&client, id, GrantScope::Once, None).await.unwrap();
    assert_eq!(adr_files(&d), ["0001-store-events.md"]);
}

/// An accept and a reject of a term at once: one wins, and the glossary
/// is as it says.
#[tokio::test(flavor = "multi_thread")]
async fn accepting_and_rejecting_a_term_at_once_leave_the_glossary_as_the_winner_says() {
    const TERMS: [&str; 5] = ["One", "Two", "Three", "Four", "Five"];
    let turns: Vec<FakeTurn> = TERMS
        .iter()
        .flat_map(|t| [term(t, "A number.", &[]), FakeTurn::text("Proposed.")])
        .collect();
    let d = daemon(turns, &[]).await;
    let (client, mut notes) = d.watcher().await;
    let other = d.client().await;
    for (later, name) in (0u64..).zip(TERMS) {
        run_to_end(&client, &mut notes, "@product-owner a word", "completed").await;
        let waiting = terms(&client).await;
        let [(id, _)] = waiting.as_slice() else {
            panic!("one term: {waiting:?}");
        };
        let id = *id;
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
        let row = format!("| {name} | A number. |");
        assert_eq!(glossary(&d).contains(&row), accepted.is_ok(), "{name}");
    }
}

/// A run that answers another bot's question only reads (spec §5.5): it
/// proposes nothing, whatever its rules.
#[tokio::test(flavor = "multi_thread")]
async fn a_bot_answering_a_question_proposes_nothing() {
    let d = daemon(
        vec![
            FakeTurn::call(
                "",
                "ask_bot",
                &json!({ "bot": "product-owner", "question": "What's an order?" }),
            ),
            term("Order", "What a customer buys.", &[]),
            adr("orders", ADR),
            FakeTurn::text("What a customer buys."),
            FakeTurn::text("OK."),
        ],
        &[],
    )
    .await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(
        &client,
        &mut notes,
        "@developer what's an order?",
        "completed",
    )
    .await;
    // The answering run's last request holds what both calls were told.
    let refused: Vec<String> = tool_results(&d.fake.requests()[3].messages)
        .into_iter()
        .filter(|t| t.starts_with("Not run: you're answering another bot's question"))
        .collect();
    assert_eq!(refused.len(), 2, "{:?}", told(&d));
    assert!(approvals(&client).await.is_empty());
    assert!(!d.factory_path().join("knowledge").exists());
}

/// A decision's text is yours to edit, checked as the bot's was, and
/// checked again as it's written: a secret the run's project knows by then
/// is never written to the factory.
#[tokio::test(flavor = "multi_thread")]
async fn a_decision_s_text_is_checked_when_edited_and_written() {
    const VALUE: &str = "tok-4f9a2c7e1b";
    let d = daemon(
        vec![adr("store-events", ADR), FakeTurn::text("Proposed.")],
        &[],
    )
    .await;
    let project = tempfile::tempdir().expect("a project");
    d.link(project.path()).await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@product-owner decide", "completed").await;
    let [(id, _)] = decisions(&client).await.try_into().expect("one decision");
    for (bad, says) in [("", "the text is empty"), ("a\u{202E}b", "U+202E")] {
        refused(
            &edit(&client, id, bad).await.unwrap_err(),
            code::INVALID_PARAMS,
            says,
        );
    }
    let mine = format!("{ADR}Call it with {VALUE}.\n");
    edit(&client, id, &mine).await.expect("no secret known yet");
    std::fs::write(project.path().join(".env"), format!("API_TOKEN={VALUE}\n")).unwrap();
    let e = resolve(&client, id, GrantScope::Once, None)
        .await
        .unwrap_err();
    refused(&e, code::CONFLICT, "looks like a secret");
    assert!(adr_files(&d).is_empty());
    edit(&client, id, ADR).await.expect("yours");
    resolve(&client, id, GrantScope::Once, None).await.unwrap();
    assert_eq!(adr_files(&d), ["0001-store-events.md"]);
}

/// An accept and a reject of a decision at once: one wins, and the
/// decision is made only if it's the accept.
#[tokio::test(flavor = "multi_thread")]
async fn accepting_and_rejecting_a_decision_at_once_make_it_only_for_the_accept() {
    const NAMES: [&str; 5] = ["one", "two", "three", "four", "five"];
    let turns: Vec<FakeTurn> = NAMES
        .iter()
        .flat_map(|n| [adr(n, ADR), FakeTurn::text("Proposed.")])
        .collect();
    let d = daemon(turns, &[]).await;
    let (client, mut notes) = d.watcher().await;
    let other = d.client().await;
    for (later, name) in (0u64..).zip(NAMES) {
        run_to_end(&client, &mut notes, "@product-owner decide", "completed").await;
        let [(id, _)] = decisions(&client).await.try_into().expect("one decision");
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
        let made = adr_files(&d)
            .iter()
            .any(|f| f.ends_with(&format!("-{name}.md")));
        assert_eq!(made, accepted.is_ok(), "{name}");
    }
}
