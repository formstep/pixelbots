//! `#62` in your message names card 62 (spec §6.2): every bot you ask reads
//! it, and the card lists the messages that name it. A message that names one
//! card and its own bot alone goes to the card, where that bot works it. Only
//! what you type names a card: shell output and bots' words start nothing.

use crate::harness::{
    Daemon, board_rules, call, command, event, events, next_ask, next_event, post, resolve, runs,
};
use forge::client::Client;
use forge_llm::FakeTurn;
use forge_proto::{
    CardColumn, CardDetail, CardInfo, GrantScope, Notification, PostParams, PostPreview,
    ProjectInfo, RunSummary, ShellRecordParams, method,
};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use tokio::sync::mpsc::UnboundedReceiver;

async fn card(client: &Client, fields: Value) -> CardInfo {
    call(client, method::CARD_CREATE, fields).await
}

async fn shown(client: &Client, number: u64) -> CardDetail {
    call(client, method::CARD_SHOW, json!({ "number": number })).await
}

fn kinds(detail: &CardDetail) -> Vec<&str> {
    detail.activity.iter().map(|e| e.kind.as_str()).collect()
}

/// What forge's notices have said, oldest first.
async fn notices(client: &Client) -> Vec<String> {
    events(client)
        .await
        .into_iter()
        .filter(|e| e.kind == "message.posted" && e.data["author_kind"] == "forge")
        .filter_map(|e| e.data["text"].as_str().map(String::from))
        .collect()
}

/// The text of every model request that says `needle`.
fn asked_with(d: &Daemon, needle: &str) -> Vec<String> {
    d.fake
        .requests()
        .iter()
        .map(|r| {
            r.messages
                .iter()
                .map(|m| m.content.as_str())
                .collect::<Vec<_>>()
                .join("\n")
        })
        .filter(|text| text.contains(needle))
        .collect()
}

/// Which bot each run posting `text` in `#all` would start, and the card
/// it would work, with where the message goes: the confirm line.
async fn planned(client: &Client, text: &str) -> (String, Vec<(String, Option<u64>)>) {
    let preview = previewed(client, text).await;
    let runs = preview.runs.into_iter().map(|r| (r.bot, r.card));
    (preview.channel, runs.collect())
}

/// What posting `text` in `#all` would start.
async fn previewed(client: &Client, text: &str) -> PostPreview {
    call(
        client,
        method::CHANNEL_PREVIEW,
        serde_json::to_value(PostParams {
            factory: None,
            channel: "all".into(),
            text: text.into(),
        })
        .expect("params"),
    )
    .await
}

/// Wait until every one of `runs` has ended, in whatever order.
async fn all_ended(notes: &mut UnboundedReceiver<Notification>, runs: &[RunSummary]) {
    let mut open: BTreeSet<String> = runs.iter().map(|r| format!("run:{}", r.number)).collect();
    while !open.is_empty() {
        let ended = next_event(notes, "the runs' ends", |e| {
            e.kind == "run.completed" && open.contains(&e.subject)
        })
        .await;
        open.remove(&ended.subject);
    }
}

/// The TUI draws as a link exactly the cards forged gives a bot: its copy
/// of the rule (it depends on forge-proto only) says what forge-core's
/// does, on every case either refuses and on many texts of the pieces that
/// start, end or break a card's number.
#[test]
fn the_tui_links_the_cards_forged_reads() {
    const PIECES: [&str; 22] = [
        "#",
        "##",
        "#0",
        "#7",
        "#62",
        "#1234567890123",
        "#000000000012",
        " ",
        "\n",
        "(",
        ")",
        "run ",
        "Runs ",
        "runs",
        "*",
        "**",
        "é",
        "\u{3000}",
        "-",
        "_",
        "a",
        "9",
    ];
    let texts = [
        "#62 then (#7), #61. and #62 again",
        "page#62 #62abc #62-x #62_x #62# ##62 &#62; # 62 #all # #",
        "#0 #1234567890123 #123456789012",
        "run #5 Runs  #6 (run\n#7) overrun #8 run: #9 rerun #10 run#11",
        "é #62, ünï #63\t#64\n#65!",
        "#1 #2 #3 #4 #5 #6 #7",
        "**#62, r/x**: *#63* a*#64 run **#65** **run** #66 * #67",
        "x.#62 \"#63\" [#64] (#65)",
    ];
    let mut next = forge_testkit::random::numbers(7);
    let made = std::iter::repeat_with(|| {
        let pieces = 1 + next(12);
        (0..pieces).map(|_| PIECES[next(PIECES.len())]).collect()
    });
    let mut found = 0;
    for text in texts.map(String::from).into_iter().chain(made.take(20_000)) {
        let core: Vec<(std::ops::Range<usize>, u64)> = forge_core::chat::card_spans(&text)
            .into_iter()
            .map(|(at, n)| (at, u64::try_from(n).expect("positive")))
            .collect();
        assert_eq!(forge::cards::card_spans(&text), core, "{text:?}");
        found += core.len();
    }
    assert!(found > 2_000, "{found}");
}

#[tokio::test(flavor = "multi_thread")]
async fn naming_cards_gives_bots_their_context_and_one_to_its_own_bot_alone_is_its_work() {
    let d = Daemon::start(["Read.", "Read it.", "On it."].map(FakeTurn::text)).await;
    let (client, mut notes) = d.watcher().await;
    let export = card(
        &client,
        json!({
            "title": "Export orders as CSV",
            "description": "GET /orders.csv with a header row",
            "assignee": { "bot": "developer" },
        }),
    )
    .await;
    let yours = card(
        &client,
        json!({ "title": "Pick the CSV columns", "assignee": "you" }),
    )
    .await;
    let text = format!(
        "@developer @lead take #{}, and see #{} first",
        export.number, yours.number
    );

    // Asked with another, and about another card, its bot only reads it.
    let both = vec![("developer".to_string(), None), ("lead".to_string(), None)];
    assert_eq!(
        planned(&client, &text).await,
        ("all".to_string(), both.clone())
    );

    let posted = post(&client, "all", &text).await;
    all_ended(&mut notes, &posted.runs).await;
    let mut worked: Vec<(String, Option<u64>)> = runs(&client)
        .await
        .into_iter()
        .map(|r| (r.bot, r.card))
        .collect();
    worked.sort();
    assert_eq!(worked, both);

    let export = shown(&client, export.number).await;
    assert_eq!(
        export.card.column,
        CardColumn::Backlog,
        "a card read moves nowhere"
    );
    assert_eq!(kinds(&export), ["card.created", "card.mentioned"]);
    let mentioned = &export.activity[1].data;
    assert_eq!(
        (mentioned["channel"].as_str(), mentioned["by"].as_str()),
        (Some("all"), Some("you"))
    );
    let yours = shown(&client, yours.number).await;
    assert_eq!(kinds(&yours), ["card.created", "card.mentioned"]);

    // Both read both cards as they were when they started.
    let read = asked_with(&d, "Pick the CSV columns");
    assert_eq!(read.len(), 2, "{read:?}");
    for read in &read {
        for given in [
            "Its description, written by you:\nGET /orders.csv with a header row",
            "in the column Backlog; its bot is developer. It's here to read",
        ] {
            assert!(read.contains(given), "{read}");
        }
    }
    assert_eq!(asked_with(&d, "it's your task now").len(), 0);

    // Named to its bot alone, and no other card: that's work on the card,
    // where the message goes.
    let n = export.card.number;
    let text = format!("@developer #{n} please");
    let works = vec![("developer".to_string(), Some(n))];
    assert_eq!(planned(&client, &text).await, (format!("#{n}"), works));
    let posted = post(&client, "all", &text).await;
    assert_eq!(posted.message.channel, format!("#{n}"));
    assert_eq!(posted.runs[0].card, Some(n));
    all_ended(&mut notes, &posted.runs).await;
    assert_eq!(asked_with(&d, "it's your task now").len(), 1);
    let export = shown(&client, n).await;
    assert_eq!(export.card.column, CardColumn::InProgress);
    assert_eq!(
        kinds(&export)[2..],
        ["card.moved", "card.started", "run.completed"]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_card_its_bot_cant_work_now_is_only_read_and_forge_says_why() {
    let d = Daemon::start([
        FakeTurn::text("One."),
        FakeTurn::text("Two."),
        FakeTurn::text("Three."),
    ])
    .await;
    let (client, mut notes) = d.watcher().await;
    let developer = json!({ "bot": "developer" });
    let done = card(&client, json!({ "title": "Old", "assignee": developer })).await;
    let done: CardInfo = call(
        &client,
        method::CARD_MOVE,
        json!({ "number": done.number, "version": done.version, "column": "done" }),
    )
    .await;
    let first = card(&client, json!({ "title": "Endpoint" })).await;
    let waiting = card(
        &client,
        json!({ "title": "Docs", "assignee": developer, "blocked_by": [first.number] }),
    )
    .await;
    let elsewhere = card(&client, json!({ "title": "Port", "assignee": developer })).await;
    let number = i64::try_from(elsewhere.number).expect("a card number");
    d.store()
        .write(0, move |tx| {
            tx.conn().execute(
                "UPDATE cards SET project = 'shop' WHERE number = ?1",
                [number],
            )?;
            Ok(())
        })
        .await
        .expect("a card on a project not linked here");

    for (card, why) in [
        (&done, "it's done".to_string()),
        (&waiting, format!("it waits for #{}", first.number)),
        (
            &elsewhere,
            "it's on `shop`, which isn't linked on this Mac; link it with `forge project link \
             shop <folder>`"
                .to_string(),
        ),
    ] {
        let posted = post(&client, "all", &format!("@developer #{}", card.number)).await;
        let run = &posted.runs[0];
        event(&mut notes, "run.completed", &format!("run:{}", run.number)).await;
        assert_eq!(run.card, None, "#{}", card.number);
        let said = notices(&client).await;
        let expected = format!(
            "developer answers as run #{} without working on #{} as its card: {why}.",
            run.number, card.number
        );
        assert!(said.contains(&expected), "{said:?}");
        let after = shown(&client, card.number).await;
        assert_eq!(after.card.column, card.column, "#{} stays", card.number);
        assert!(!kinds(&after).contains(&"card.started"), "#{}", card.number);
    }
    assert_eq!(
        asked_with(&d, "It's here to read").len(),
        3,
        "each still reads its card"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn of_two_messages_at_once_one_starts_the_card_and_one_run_follows_for_the_other() {
    let d = Daemon::start([
        command("cargo test"),
        FakeTurn::text("Stopped."),
        command("cargo test"),
        FakeTurn::text("Stopped too."),
    ])
    .await;
    let dir = tempfile::tempdir().expect("temp project");
    forge_testkit::write(dir.path(), "src/lib.rs", "fn main() {}\n");
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    let export = card(
        &client,
        json!({ "title": "Export", "assignee": { "bot": "developer" } }),
    )
    .await;
    let n = export.number;

    // Its command asks, so the first run goes on until both are in.
    let (take, too) = (
        format!("@developer take #{n}"),
        format!("@developer #{n} too"),
    );
    let (one, two) = tokio::join!(post(&client, "all", &take), post(&client, "all", &too));
    for posted in [&one, &two] {
        assert_eq!(posted.message.channel, format!("#{n}"));
    }
    let (started, kept) = if one.runs.is_empty() {
        (two, one)
    } else {
        (one, two)
    };
    assert_eq!((started.runs.len(), started.note), (1, None));
    assert_eq!(started.runs[0].card, Some(n));
    let waits = format!(
        "it waits on #{n}: its run #1 is still going, and developer reads it when that ends"
    );
    assert_eq!((kept.runs, kept.note), (Vec::new(), Some(waits)));

    for run in ["run:1", "run:2"] {
        let ask = next_ask(&mut notes).await;
        resolve(&client, ask, GrantScope::Deny, None)
            .await
            .expect("denied");
        event(&mut notes, "run.completed", run).await;
    }
    let all = runs(&client).await;
    assert_eq!(all.len(), 2, "{all:?}");
    assert!(all.iter().all(|r| r.card == Some(n)), "{all:?}");
    let export = shown(&client, n).await;
    assert_eq!(
        kinds(&export)
            .iter()
            .filter(|k| **k == "card.started")
            .count(),
        2
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn only_what_you_type_names_a_card() {
    let d = Daemon::start([FakeTurn::text("Seen."), FakeTurn::text("Card #1 is done.")]).await;
    let (client, mut notes) = d.watcher().await;
    let export = card(
        &client,
        json!({ "title": "Export", "assignee": { "bot": "developer" } }),
    )
    .await;
    assert_eq!(export.number, 1);

    // What a command printed, shared in the developer's chat: the
    // developer reacts, but the output names nothing.
    let shared: forge_proto::PostResult = call(
        &client,
        method::SHELL_RECORD,
        serde_json::to_value(ShellRecordParams {
            factory: None,
            channel: "@developer".into(),
            command: "git log --oneline".into(),
            cwd: std::env::temp_dir().display().to_string(),
            output: "abc123 Fix #1 export".into(),
            exit_code: Some(0),
        })
        .expect("params"),
    )
    .await;
    let run = &shared.runs[0];
    event(&mut notes, "run.completed", &format!("run:{}", run.number)).await;
    assert_eq!(run.card, None);
    assert_eq!(
        asked_with(&d, "Your message names these cards"),
        [] as [String; 0]
    );

    // A bot writing `#1` is listed on the card, and starts nothing.
    let asked = post(&client, "all", "@developer how's the export?").await;
    event(
        &mut notes,
        "run.completed",
        &format!("run:{}", asked.runs[0].number),
    )
    .await;
    assert_eq!(runs(&client).await.len(), 2, "no run from the bot's words");
    let export = shown(&client, 1).await;
    assert_eq!(export.card.column, CardColumn::Backlog);
    assert_eq!(kinds(&export), ["card.created", "card.mentioned"]);
    assert_eq!(export.activity[1].data["by"], "bot:developer");
}

/// A bot changes cards only on its run's board, so your message about a
/// card has it run there: "move it" under another project's board works.
/// Where the cards don't say which one project, it's the default.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_is_on_the_project_of_the_cards_your_message_names() {
    let move_it = json!({ "card": 2, "column": "review", "reason": "you asked" });
    let turns = [
        FakeTurn::call("", "move_card", &move_it),
        FakeTurn::text("Moved."),
    ];
    let d = Daemon::start_with(
        turns
            .into_iter()
            .chain((0..7).map(|_| FakeTurn::text("Read it."))),
        |f| board_rules(f, "lead", "move_card = \"always\""),
    )
    .await;
    let folder = || tempfile::tempdir().expect("a project");
    let (app, shop) = (folder(), folder());
    let (client, mut notes) = d.watcher().await;
    for (id, dir) in [("app", &app), ("shop", &shop)] {
        let link = json!({ "project": id, "path": dir.path().display().to_string() });
        let _: ProjectInfo = call(&client, method::PROJECT_LINK, link).await;
    }
    // #1 on app, the default; #2 and #3 on shop; #4 on one not linked here;
    // #5 on the factory's own board.
    for on in ["app", "shop", "shop", "shop"] {
        card(&client, json!({ "title": "Export", "project": on })).await;
    }
    card(&client, json!({ "title": "Name the bots" })).await;
    d.store()
        .write(0, |tx| {
            let sql = "UPDATE cards SET project = 'gone' WHERE number = 4";
            Ok(tx.conn().execute(sql, []).map(drop)?)
        })
        .await
        .expect("a card on a project not linked here");

    for (text, on) in [
        ("@lead move it\nfrom board · #2", "shop"),
        ("@lead compare #2 and #3", "shop"),
        ("@lead compare #2 and #1", "app"),
        ("@lead compare #2, #1 and #3", "app"),
        ("@lead what about #4", "app"),
        ("@lead what about #99", "app"),
        ("@lead what about #5", "app"),
        ("@lead compare #2 and #5", "app"),
    ] {
        // You're told of a project that isn't the default one.
        let preview = previewed(&client, text).await;
        let told = (on != "app").then_some(on);
        assert_eq!(preview.runs[0].project.as_deref(), told, "{text}");
        let posted = post(&client, "all", text).await;
        let run = &posted.runs[0];
        event(&mut notes, "run.completed", &format!("run:{}", run.number)).await;
        assert_eq!(run.project.as_deref(), Some(on), "{text}");
        assert_eq!(run.card, None, "{text}");
    }
    assert_eq!(shown(&client, 2).await.card.column, CardColumn::Review);
}

/// A card's project is where your message has its bot work, not where words
/// you didn't write do: what a command printed, or another bot's mention
/// you said yes to, keep the default one.
#[tokio::test(flavor = "multi_thread")]
async fn only_what_you_type_takes_a_run_to_another_project() {
    let turns = ["Seen.", "@developer look at #1", "Looked."].map(FakeTurn::text);
    let d = Daemon::start(turns).await;
    let (client, mut notes) = d.watcher().await;
    let folder = || tempfile::tempdir().expect("a project");
    let (app, shop) = (folder(), folder());
    for (id, dir) in [("app", &app), ("shop", &shop)] {
        let link = json!({ "project": id, "path": dir.path().display().to_string() });
        let _: ProjectInfo = call(&client, method::PROJECT_LINK, link).await;
    }
    card(&client, json!({ "title": "Export", "project": "shop" })).await;

    let shared: forge_proto::PostResult = call(
        &client,
        method::SHELL_RECORD,
        json!({ "channel": "@developer", "command": "git log --oneline",
            "cwd": std::env::temp_dir(), "output": "abc123 Fix #1 export", "exit_code": 0 }),
    )
    .await;
    let run = &shared.runs[0];
    event(&mut notes, "run.completed", &format!("run:{}", run.number)).await;
    assert_eq!(run.project.as_deref(), Some("app"));

    post(&client, "all", "@lead who takes the export?").await;
    let asked = next_event(&mut notes, "the mention's ask", |e| {
        e.kind == "approval.requested"
    })
    .await;
    let id = asked.data["id"].as_u64().expect("its id");
    resolve(&client, id, GrantScope::Once, None)
        .await
        .expect("the mention is let through");
    let led = crate::harness::eventually("the mention starts developer", async || {
        let all = runs(&client).await;
        all.into_iter().find(|r| r.number == 3)
    })
    .await;
    assert_eq!(
        (led.bot.as_str(), led.project.as_deref()),
        ("developer", Some("app"))
    );
}
