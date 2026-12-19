//! Bots' board tools (spec §8.1, §10.1): a bot makes a card or comments on
//! one, as itself, on its run's board, each action decided by its own rule
//! like a file action; what can't be written is refused before any ask.

use crate::harness::{
    Daemon, bot_toml, event, events, last_results, next_ask, permission, post, resolve, run_to_end,
    stored_asks,
};
use forge::client::Client;
use forge_llm::FakeTurn;
use forge_proto::{
    Actor, ApprovalInfo, ApprovalKind, ApprovalListParams, ApprovalNotice, ApprovalParams,
    AskTarget, BoardInfo, CardColumn, CardDetail, CardInfo, CardPriority, GrantScope, Keep,
    MessageInfo, Trust, code, method,
};
use serde_json::{Value, json};
use std::path::Path;

const DENIED: &str =
    "You denied this; nothing was run. Don't try it another way; ask in the chat if you need it.";

/// The model makes a card titled `title`, saying why.
fn create(title: &str) -> FakeTurn {
    FakeTurn::call(
        "",
        "create_card",
        &json!({ "title": title, "reason": "found it" }),
    )
}

/// The model makes a card with all a card takes, `secret` in each part.
fn create_whole(secret: &str) -> FakeTurn {
    let card = json!({
        "title": format!("First {secret}"),
        "description": format!("{}{secret}", "long ".repeat(500)),
        "labels": ["ci", format!("x {secret}")],
        "priority": "urgent",
        "reason": "found it",
    });
    FakeTurn::call("", "create_card", &card)
}

/// What the ask for [`create_whole`] shows.
fn whole_as_asked() -> AskTarget {
    AskTarget::Card {
        project: Some("app".into()),
        title: "First [redacted]".into(),
        description: format!("{}[redacted]", "long ".repeat(500)),
        labels: vec!["ci".into(), "x [redacted]".into()],
        priority: Some(CardPriority::Urgent),
        ready: None,
    }
}

/// The model comments on card `card`, saying why.
fn comment(card: u64, text: &str) -> FakeTurn {
    FakeTurn::call(
        "",
        "comment_on_card",
        &json!({ "card": card, "text": text, "reason": "to say so" }),
    )
}

/// developer's `[permissions.board]`.
fn board_rules(factory: &Path, rules: &str) {
    bot_toml(
        factory,
        "developer",
        &format!("[permissions.board]\n{rules}"),
    );
}

/// A factory policy for every bot.
fn policy(factory: &Path, toml: &str) {
    forge_testkit::write(factory, "policies/caps.toml", toml);
}

async fn call<R: serde::de::DeserializeOwned>(client: &Client, method: &str, params: Value) -> R {
    client
        .call(method, params.clone())
        .await
        .unwrap_or_else(|e| panic!("{method} {params}: {e}"))
}

/// A card you make on the default board.
async fn yours(client: &Client, title: &str) -> CardInfo {
    call(client, method::CARD_CREATE, json!({ "title": title })).await
}

async fn card(client: &Client, n: u64) -> CardDetail {
    call(client, method::CARD_SHOW, json!({ "number": n })).await
}

/// Card `n`'s comments: who wrote each, what, and how far it's trusted.
async fn comments(client: &Client, n: u64) -> Vec<(Actor, String, Trust)> {
    card(client, n)
        .await
        .comments
        .into_iter()
        .map(|c| (c.author, c.text, c.trust))
        .collect()
}

/// The cards on the default board, by number and who made them.
async fn board(client: &Client) -> Vec<(u64, Actor)> {
    let shown: BoardInfo = call(client, method::BOARD_SHOW, json!({})).await;
    shown
        .cards
        .into_iter()
        .map(|c| (c.number, c.created_by))
        .collect()
}

fn developer() -> Actor {
    Actor::Bot("developer".into())
}

/// The tools the run's session was offered, as of the model's request `n`.
fn offered(d: &Daemon, n: usize) -> Vec<String> {
    d.fake.requests()[n]
        .tools
        .iter()
        .map(|t| t.name.clone())
        .collect()
}

/// The permission decisions so far: capability, outcome, where from.
async fn decisions(client: &Client) -> Vec<(String, String, Value)> {
    events(client)
        .await
        .into_iter()
        .filter(|e| e.kind == "permission.decided")
        .map(|e| {
            let text = |k: &str| e.data[k].as_str().unwrap_or("?").to_string();
            (
                text("capability"),
                text("outcome"),
                e.data["source"].clone(),
            )
        })
        .collect()
}

async fn approvals(client: &Client, all: bool) -> Vec<ApprovalInfo> {
    client
        .call(
            method::APPROVAL_LIST,
            ApprovalListParams {
                factory: None,
                all,
                limit: 50,
            },
        )
        .await
        .expect("approval.list")
}

async fn approval(client: &Client, id: u64) -> ApprovalInfo {
    client
        .call(method::APPROVAL_GET, ApprovalParams { factory: None, id })
        .await
        .expect("approval.get")
}

/// What was asked in `#all`, as each ask's notice says it.
async fn asked_in_chat(client: &Client) -> Vec<String> {
    let history: Vec<MessageInfo> = call(
        client,
        method::CHANNEL_HISTORY,
        json!({ "channel": "all", "limit": 200 }),
    )
    .await;
    history
        .into_iter()
        .filter(|m| matches!(m.approval, Some(ApprovalNotice::Asks { .. })))
        .map(|m| m.text)
        .collect()
}

/// What an ask for a card on project `app`'s board names.
fn card_in_app(title: &str) -> AskTarget {
    AskTarget::Card {
        project: Some("app".into()),
        title: title.into(),
        description: String::new(),
        labels: Vec::new(),
        priority: None,
        ready: None,
    }
}

/// A daemon with the project `app` linked, so cards you make go on its board.
async fn in_app(
    turns: impl IntoIterator<Item = FakeTurn>,
    setup: impl FnOnce(&Path),
) -> (Daemon, tempfile::TempDir) {
    let d = Daemon::start_with(turns, setup).await;
    let dir = tempfile::tempdir().expect("a project");
    d.link(dir.path()).await;
    (d, dir)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bot_makes_a_card_and_comments_as_itself_on_its_runs_board() {
    let secret = "ghp_abcdefghijklmnopqrstuvwxyz0123456789";
    let made = FakeTurn::call(
        "",
        "create_card",
        &json!({ "title": format!(" Flaky with {secret} "),
            "description": format!("Fails one run in five with {secret}."),
            "labels": ["tests", "tests", secret], "priority": "high" }),
    );
    let (d, _dir) = in_app(
        [
            made,
            comment(1, "Seen it fail twice."),
            FakeTurn::text("Done."),
        ],
        |f| board_rules(f, "create_card = \"always\"\ncomment = \"always\""),
    )
    .await;
    let (client, mut notes) = d.watcher().await;
    yours(&client, "Checkout is slow").await;
    run_to_end(&client, &mut notes, "@developer look", "completed").await;

    assert_eq!(
        last_results(&d),
        [
            "Made card #2 \"Flaky with [redacted]\" in Backlog of project `app`'s board.",
            "Commented on card #1."
        ]
    );
    let new = card(&client, 2).await.card;
    assert_eq!(
        (
            new.project.as_deref(),
            new.column,
            &new.created_by,
            &new.assignee
        ),
        (Some("app"), CardColumn::Backlog, &developer(), &None),
        "in Backlog of the run's board, made by the bot, nobody's"
    );
    assert_eq!(
        (new.priority, new.labels),
        (
            CardPriority::High,
            vec!["tests".into(), "[redacted]".into()]
        )
    );
    assert_eq!(
        (new.title.as_str(), new.description.as_str()),
        (
            "Flaky with [redacted]",
            "Fails one run in five with [redacted]."
        )
    );
    assert_eq!(
        comments(&client, 1).await,
        [(developer(), "Seen it fail twice.".into(), Trust::Bot)]
    );
    let all = events(&client).await;
    let by = |kind: &str, subject: &str| {
        let e = all.iter().find(|e| e.kind == kind && e.subject == subject);
        e.map(|e| e.data["by"].clone())
    };
    assert_eq!(by("card.created", "card:2"), Some(json!("bot:developer")));
    assert_eq!(by("card.commented", "card:1"), Some(json!("bot:developer")));
    let tools = offered(&d, 0);
    assert!(
        tools.contains(&"create_card".into()) && tools.contains(&"comment_on_card".into()),
        "{tools:?}"
    );
    assert_eq!(
        decisions(&client).await,
        [
            ("board.create_card".into(), "allow".into(), json!("bot")),
            ("board.comment".into(), "allow".into(), json!("bot")),
        ]
    );
    assert!(
        approvals(&client, true).await.is_empty(),
        "nothing was asked"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn without_a_project_a_card_goes_on_the_factorys_board_and_comments_stay_on_their_board() {
    let d = Daemon::start_with(
        [
            create("Write the docs"),
            comment(1, "I'll take the docs."),
            FakeTurn::text("1"),
            comment(1, "On the wrong board."),
            FakeTurn::text("2"),
        ],
        |f| board_rules(f, "create_card = \"always\"\ncomment = \"always\""),
    )
    .await;
    let (client, mut notes) = d.watcher().await;
    // No project linked: your card and the bot's are on the factory's board.
    yours(&client, "Docs for the API").await;
    run_to_end(&client, &mut notes, "@developer docs", "completed").await;
    assert_eq!(
        offered(&d, 0),
        [
            "create_card",
            "comment_on_card",
            "save_memory",
            "leave_note",
            "ask_bot"
        ]
    );
    assert_eq!(
        last_results(&d),
        [
            "Made card #2 \"Write the docs\" in Backlog of the factory's board.",
            "Commented on card #1."
        ]
    );
    assert_eq!(card(&client, 2).await.card.project, None);

    // In a project, card #1 is on another board.
    let dir = tempfile::tempdir().expect("a project");
    d.link(dir.path()).await;
    run_to_end(&client, &mut notes, "@developer again", "completed").await;
    assert_eq!(
        last_results(&d),
        [
            "Card #1 is on another board; you comment only on cards of project `app`'s board. \
             Nothing was written."
        ]
    );
    assert_eq!(comments(&client, 1).await.len(), 1, "nothing more on #1");
}

/// Calls whose card or comment can't be written, and what each is told.
fn unwritable() -> Vec<(FakeTurn, &'static str)> {
    let card = |args: Value| FakeTurn::call("", "create_card", &args);
    let on = |args: Value| FakeTurn::call("", "comment_on_card", &args);
    let invalid = "The arguments for `";
    vec![
        (
            create(&"t".repeat(201)),
            "Nothing was written: a title is one line of at most 200 characters.",
        ),
        (
            create("two\nlines"),
            "Nothing was written: a title is one line of at most 200 characters.",
        ),
        (
            card(json!({ "title": "x", "description": "d".repeat(100_001) })),
            "Nothing was written: the description is too long.",
        ),
        (
            create("Export\u{202E}VSC"),
            "Nothing was written: the title holds a character you wouldn't see (U+202E).",
        ),
        (
            comment(1, "fine\u{E0041}"),
            "Nothing was written: the comment holds a character you wouldn't see (U+E0041).",
        ),
        (
            card(
                json!({ "title": "x", "labels": (0..21).map(|n| n.to_string()).collect::<Vec<_>>() }),
            ),
            "Nothing was written: a card has at most 20 labels.",
        ),
        (card(json!({ "title": "x", "column": "ready" })), invalid),
        (
            card(json!({ "title": "x", "assignee": { "bot": "developer" } })),
            invalid,
        ),
        (card(json!({ "title": "x", "created_by": "you" })), invalid),
        (
            comment(99, "hi"),
            "There's no card #99; nothing was written.",
        ),
        (
            comment(1, " \n "),
            "Nothing was written: the comment is empty.",
        ),
        (
            comment(1, &"c".repeat(100_001)),
            "Nothing was written: the comment is too long.",
        ),
        (
            on(json!({ "card": 1, "text": "hi", "trust": "you" })),
            invalid,
        ),
        (
            on(json!({ "card": 1, "text": "hi", "author": "you" })),
            invalid,
        ),
    ]
}

#[tokio::test(flavor = "multi_thread")]
async fn a_board_call_that_cant_be_written_is_refused_before_any_ask() {
    let calls = unwritable();
    let told: Vec<&str> = calls.iter().map(|(_, t)| *t).collect();
    // Every rule is left out, so each call that could be written would ask.
    let turns = calls
        .into_iter()
        .map(|(turn, _)| turn)
        .chain([FakeTurn::text("Done.")]);
    let (d, _dir) = in_app(turns, |_| {}).await;
    let (client, mut notes) = d.watcher().await;
    yours(&client, "Checkout is slow").await;
    run_to_end(&client, &mut notes, "@developer look", "completed").await;

    let results = last_results(&d);
    assert_eq!(results.len(), told.len());
    for (result, told) in results.iter().zip(told) {
        assert!(result.starts_with(told), "{result}");
    }
    assert!(
        approvals(&client, true).await.is_empty(),
        "nothing was asked"
    );
    assert_eq!(board(&client).await, [(1, Actor::You)], "no card was made");
    assert!(
        comments(&client, 1).await.is_empty(),
        "no comment was written"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_never_from_the_bot_or_a_policy_refuses_and_hides_the_tool() {
    let (d, _dir) = in_app(
        [create("A"), comment(1, "B"), FakeTurn::text("Done.")],
        |f| {
            board_rules(f, "create_card = \"never\"\ncomment = \"always\"");
            policy(f, "board = { comment = \"never\" }\n");
        },
    )
    .await;
    let (client, mut notes) = d.watcher().await;
    yours(&client, "Checkout is slow").await;
    run_to_end(&client, &mut notes, "@developer look", "completed").await;

    assert_eq!(
        last_results(&d),
        [
            "This bot may never create cards (set in the bot's bot.toml).",
            "This bot may never comment on cards (set in a factory policy)."
        ]
    );
    let tools = offered(&d, 0);
    assert!(
        !tools.contains(&"create_card".into()) && !tools.contains(&"comment_on_card".into()),
        "a `never` hides the tool: {tools:?}"
    );
    assert_eq!(
        decisions(&client).await,
        [
            ("board.create_card".into(), "deny".into(), json!("bot")),
            (
                "board.comment".into(),
                "deny".into(),
                json!("factory_policy")
            ),
        ]
    );
    assert!(
        approvals(&client, true).await.is_empty(),
        "a `never` isn't asked"
    );
    assert_eq!(board(&client).await, [(1, Actor::You)]);
    assert!(comments(&client, 1).await.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_board_ask_shows_what_the_bot_would_write_and_answers_reach_as_far_as_you_said() {
    let secret = "ghp_abcdefghijklmnopqrstuvwxyz0123456789";
    let (mut d, _dir) = in_app(
        [
            create_whole(secret),
            create("Second"),
            comment(1, &format!("Token {secret} works.")),
            comment(1, "Again."),
            create("Third"),
            create("Fourth"),
            FakeTurn::text("Done."),
        ],
        |_| {},
    )
    .await;
    let (client, mut notes) = d.watcher().await;
    yours(&client, "Checkout is slow").await;
    let run = post(&client, "all", "@developer look").await.runs[0].number;

    let first = approval(&client, next_ask(&mut notes).await).await;
    let asked = permission(&first);
    assert_eq!(
        (&asked.target, asked.reason.as_deref(), &asked.keep),
        (
            &whole_as_asked(),
            Some("found it"),
            &Keep::Rules(vec!["board.create_card".into()])
        )
    );
    let edited = resolve(&client, first.id, GrantScope::Once, Some("ls")).await;
    assert_eq!(edited.map_err(|e| e.code), Err(code::INVALID_PARAMS));
    resolve(&client, first.id, GrantScope::Once, None)
        .await
        .unwrap();
    let second = next_ask(&mut notes).await;
    resolve(&client, second, GrantScope::Deny, None)
        .await
        .unwrap();

    let third = approval(&client, next_ask(&mut notes).await).await;
    let AskTarget::Comment { card, text } = &permission(&third).target else {
        panic!("a comment ask: {third:?}");
    };
    assert_eq!((*card, text.as_str()), (1, "Token [redacted] works."));
    resolve(&client, third.id, GrantScope::Run, None)
        .await
        .unwrap();
    // The run grant is for comments: the next comment doesn't ask, a card
    // still does.
    let fourth = approval(&client, next_ask(&mut notes).await).await;
    assert_eq!(permission(&fourth).target, card_in_app("Third"));
    resolve(&client, fourth.id, GrantScope::Mac, None)
        .await
        .unwrap();
    event(&mut notes, "run.completed", &format!("run:{run}")).await;

    let made = |n: u64, title: &str| {
        format!("Made card #{n} \"{title}\" in Backlog of project `app`'s board.")
    };
    let commented = "Commented on card #1.".to_string();
    assert_eq!(
        last_results(&d),
        [
            made(2, "First [redacted]"),
            DENIED.into(),
            commented.clone(),
            commented,
            made(3, "Third"),
            made(4, "Fourth"),
        ]
    );
    let written: Vec<String> = comments(&client, 1)
        .await
        .into_iter()
        .map(|c| c.1)
        .collect();
    assert_eq!(
        written,
        ["Token [redacted] works.", "Again."],
        "as the ask showed it"
    );
    let local = d.home.path().join("factories/test-factory/local.toml");
    let kept = std::fs::read_to_string(local).expect("local.toml");
    assert!(
        kept.contains("kind = \"board\"") && kept.contains("create_card"),
        "{kept}"
    );
    let notices = asked_in_chat(&client).await;
    assert!(
        notices.iter().any(|n| n.starts_with(
            "developer asks to create the card \"First [redacted]\" on project `app`'s board (reason: \"found it\")."
        )),
        "{notices:?}"
    );
    assert!(notices.iter().all(|n| !n.contains(secret)), "{notices:?}");
    // Nor is it kept in the asks.
    let stored = stored_asks(&mut d).await;
    assert_eq!(stored.len(), 4, "{stored:?}");
    assert!(stored.iter().all(|p| !p.contains(secret)), "{stored:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_policy_ask_caps_a_board_rule_and_a_team_answer_proposes_it() {
    let (d, _dir) = in_app(
        [
            create("Capped"),
            comment(1, "Shared."),
            comment(1, "Again."),
            FakeTurn::text("Done."),
        ],
        |f| {
            board_rules(f, "create_card = \"always\"");
            policy(f, "board = { create_card = \"ask\" }\n");
        },
    )
    .await;
    let (client, mut notes) = d.watcher().await;
    yours(&client, "Checkout is slow").await;
    let run = post(&client, "all", "@developer look").await.runs[0].number;

    let capped = approval(&client, next_ask(&mut notes).await).await;
    assert_eq!(
        permission(&capped).keep,
        Keep::OnlyOnce("a factory policy asks each time for board.create_card".into())
    );
    for keeps in [GrantScope::Run, GrantScope::Mac, GrantScope::Team] {
        let refused = resolve(&client, capped.id, keeps, None).await;
        assert_eq!(
            refused.map_err(|e| e.code),
            Err(code::CONFLICT),
            "{keeps:?}"
        );
    }
    resolve(&client, capped.id, GrantScope::Once, None)
        .await
        .unwrap();
    let shared = next_ask(&mut notes).await;
    resolve(&client, shared, GrantScope::Team, None)
        .await
        .unwrap();
    event(&mut notes, "run.completed", &format!("run:{run}")).await;

    assert_eq!(
        last_results(&d),
        [
            "Made card #2 \"Capped\" in Backlog of project `app`'s board.",
            "Commented on card #1.",
            "Commented on card #1."
        ],
        "the team answer allows the rest of the run"
    );
    let open = approvals(&client, false).await;
    let [proposal] = open.as_slice() else {
        panic!("one proposal: {open:?}");
    };
    assert_eq!(proposal.ask.kind(), ApprovalKind::Proposal);
    let forge_proto::Ask::Proposal(p) = &proposal.ask else {
        panic!("a proposal: {proposal:?}");
    };
    assert_eq!(
        (p.file.as_str(), p.rules.as_slice()),
        (
            "bots/developer/bot.toml",
            ["board.comment".to_string()].as_slice()
        )
    );
}
