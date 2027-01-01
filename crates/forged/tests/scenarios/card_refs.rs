//! `#62` in your message names card 62 (spec §6.2): every bot you ask reads
//! it, and the card lists the messages that name it. A message that names one
//! card and its own bot alone goes to the card, where that bot works it. Only
//! what you type names a card: shell output and bots' words start nothing.

use crate::harness::{
    Daemon, MAIN, board_rules, call, command, event, events, link_folder, make_project, next_ask,
    next_event, post, resolve, run_detail, runs,
};
use crate::tainted::shared_output;
use forge::client::Client;
use forge_llm::FakeTurn;
use forge_proto::{
    CardColumn, CardDetail, CardInfo, GrantScope, Notification, PostParams, PostPreview,
    RunSummary, method,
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

/// Which bot each run posting `text` in the lead's chat would start, and the card
/// it would work, with where the message goes: the confirm line.
async fn planned(client: &Client, text: &str) -> (String, Vec<(String, Option<u64>)>) {
    let preview = previewed(client, text).await;
    let runs = preview.runs.into_iter().map(|r| (r.bot, r.card));
    (preview.channel, runs.collect())
}

/// What posting `text` in the lead's chat would start.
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

#[test]
fn fence_precedence_and_quote_boundaries_keep_the_exact_recipients_and_cards() {
    for (text, names, cards) in [
        (
            "~~~sh | log\n---|---\n@qa #62\n~~~\n@lead #63",
            vec!["lead"],
            vec![63],
        ),
        (
            "| A |\n|---|\n> | `x @qa #62` | @lead #63",
            vec!["qa", "lead"],
            vec![62, 63],
        ),
        (
            "| A |\n|---|\n> | A | B |\n> |---|---|\n> | `x @qa #62` | @lead #63 |",
            vec!["lead"],
            vec![63],
        ),
    ] {
        assert_eq!(forge_core::chat::mentions(text), names, "{text:?}");
        assert_eq!(forge_core::chat::card_refs(text), cards, "{text:?}");
    }
}

#[test]
fn comment_covered_lines_update_list_position_without_opening_items() {
    for covered in ["-->", "ordinary\n  -->", "\n  -->", "- item\n  -->"] {
        let text = format!("1. item\n  <!--\n{covered}\n    > ```\n    > @qa #62\n@after");
        assert_eq!(
            forge_core::chat::mentions(&text),
            ["qa", "after"],
            "{text:?}"
        );
        let names: Vec<_> = forge_text::mention_spans(&text)
            .into_iter()
            .map(|(_, name)| name)
            .collect();
        assert_eq!(names, ["qa", "after"], "{text:?}");
        assert_eq!(forge_core::chat::card_refs(&text), [62], "{text:?}");
        let cards: Vec<_> = forge_text::card_spans(&text)
            .into_iter()
            .map(|(_, number)| number)
            .collect();
        assert_eq!(cards, [62], "{text:?}");
    }
}

#[test]
fn a_sparse_tables_backticks_are_literal() {
    let text = format!(
        "| ` @qa #62` {} |\n|-|{}",
        "a".repeat(1_000),
        "\n|b|".repeat(300)
    );
    assert_eq!(forge_core::chat::mentions(&text), ["qa"]);
    assert_eq!(forge_text::mention_spans(&text)[0].1, "qa");
    assert_eq!(forge_core::chat::card_refs(&text), [62]);
    assert_eq!(forge_text::card_spans(&text)[0].1, 62);
}

#[test]
fn sparse_table_rows_keep_outer_list_position_current() {
    for (row, heard) in [("\n|b|", true), ("\n  |b|", false)] {
        let text = format!(
            "1. item\n  | {} |\n  |-|{}\n    > ```\n    > @qa #62\n@after",
            "a".repeat(1_000),
            row.repeat(300),
        );
        let names: Vec<_> = forge_text::mention_spans(&text)
            .into_iter()
            .map(|(_, name)| name)
            .collect();
        let cards: Vec<_> = forge_text::card_spans(&text)
            .into_iter()
            .map(|(_, number)| number)
            .collect();
        let expected_names = if heard {
            vec!["qa", "after"]
        } else {
            vec!["after"]
        };
        assert_eq!(
            forge_core::chat::mentions(&text),
            expected_names,
            "row {row:?}"
        );
        assert_eq!(names, expected_names, "row {row:?}");
        assert_eq!(
            forge_core::chat::card_refs(&text),
            if heard { vec![62] } else { vec![] },
            "row {row:?}"
        );
        assert_eq!(cards, if heard { vec![62] } else { vec![] }, "row {row:?}");
    }
}

#[test]
fn tag_interiors_cannot_open_comments_over_code() {
    for tag in [
        "<a title=\"<!--\">",
        "</a title=\"<!--\">",
        "<!a title=\"<!--\">",
        "<?a title=\"<!--\">",
        "<a `>` title=\"<!--\">",
    ] {
        for (before, after) in [("", ""), ("| ", " |\n|---|")] {
            let text = format!("{before}{tag} ` @qa #62` -->{after}");
            assert!(forge_core::chat::mentions(&text).is_empty(), "{text:?}");
            assert!(forge_text::mention_spans(&text).is_empty(), "{text:?}");
            assert!(forge_core::chat::card_refs(&text).is_empty(), "{text:?}");
            assert!(forge_text::card_spans(&text).is_empty(), "{text:?}");
        }
    }
}

#[test]
fn comments_after_tags_and_escaped_tag_openers_are_still_literal() {
    for words in [
        "<a title=\"x\"> <!-- ` @qa #62` -->",
        "\\<a title=\"<!--\"> ` @qa #62` -->",
        "< <!-- ` @qa #62` -->",
    ] {
        for (before, after) in [("", ""), ("| ", " |\n|---|")] {
            let text = format!("{before}{words}{after}");
            assert_eq!(forge_core::chat::mentions(&text), ["qa"], "{text:?}");
            let names: Vec<_> = forge_text::mention_spans(&text)
                .into_iter()
                .map(|(_, name)| name)
                .collect();
            assert_eq!(names, ["qa"], "{text:?}");
            assert_eq!(forge_core::chat::card_refs(&text), [62], "{text:?}");
            let cards: Vec<_> = forge_text::card_spans(&text)
                .into_iter()
                .map(|(_, number)| number)
                .collect();
            assert_eq!(cards, [62], "{text:?}");
        }
    }
}

#[test]
fn escaped_comment_openers_leave_code_in_table_cells_and_prose() {
    for slashes in 0..=4 {
        for (before, after) in [
            ("", ""),
            ("words ", ""),
            ("| ", " |\n|---|"),
            ("| heading |\n|---|\n| ", " |"),
        ] {
            let text = format!("{before}{}<!-- ` @qa #62` -->{after}", "\\".repeat(slashes));
            let names: Vec<_> = forge_text::mention_spans(&text)
                .into_iter()
                .map(|(_, name)| name)
                .collect();
            let cards: Vec<_> = forge_text::card_spans(&text)
                .into_iter()
                .map(|(_, number)| number)
                .collect();
            let heard = slashes % 2 == 0;
            let expected_names = if heard { vec!["qa"] } else { vec![] };
            assert_eq!(
                forge_core::chat::mentions(&text),
                expected_names,
                "{text:?}"
            );
            assert_eq!(names, expected_names, "{text:?}");
            assert_eq!(
                forge_core::chat::card_refs(&text),
                if heard { vec![62] } else { vec![] },
                "{text:?}"
            );
            assert_eq!(cards, if heard { vec![62] } else { vec![] }, "{text:?}");
        }
    }
}

#[test]
fn literal_backticks_count_references_but_table_cell_code_does_not() {
    for (text, heard) in [
        ("| ` @qa #62` |", true),
        ("[a]: /url ` @qa #62`", true),
        ("[^a]: note ` @qa #62`", false),
        ("A | B\n---|---\n| ` @qa #62` | end", false),
        ("> A | B\n> ---|---\n> | ` @qa #62` | end", false),
        ("A | B\n---|---\n| x<br>` @qa #62` | end", false),
        ("> | ` @qa #62` |", true),
        ("    | ` @qa #62` |\n    |---|", true),
        ("| ` @qa #62` |\n|---|", false),
        ("| heading |\n|---|\n| ` @qa #62` |", false),
        ("- item\n  | ` @qa #62` |\n  |---|", false),
        ("| ` @qa #62` |\n|---|---|", true),
        ("| heading |\n|---|\n| <!-- ` @qa #62` --> |", true),
        ("| heading |\n|---|\n| <!-- | ` @qa #62` | --> |", false),
        ("| ` @qa #62 | x` |\n|:---:|", false),
        ("| escaped \\| ` @qa #62` |\n|---:|", false),
        ("| ` @qa #62` |\n|-x-|", true),
        ("> | ` @qa #62` |\n> |---|", false),
        ("> > | ` @qa #62` |\n> > |---|", false),
        ("- item\n  > | ` @qa #62` |\n  > |---|", false),
        ("| heading |\n|---|\n    | ` @qa #62` |", false),
        ("| heading |\n|---|\n| [a]: /url ` @qa #62` |", false),
        ("| heading |\n|---|\n| <!--\n` @qa #62` -->", false),
    ] {
        let expected_names = if heard { vec!["qa"] } else { vec![] };
        let expected_cards = if heard { vec![62] } else { vec![] };
        assert_eq!(forge_core::chat::mentions(text), expected_names, "{text:?}");
        let names: Vec<_> = forge_text::mention_spans(text)
            .into_iter()
            .map(|(_, name)| name)
            .collect();
        assert_eq!(names, expected_names, "{text:?}");
        assert_eq!(
            forge_core::chat::card_refs(text),
            expected_cards,
            "{text:?}"
        );
        let cards: Vec<_> = forge_text::card_spans(text)
            .into_iter()
            .map(|(_, number)| number)
            .collect();
        let expected_cards: Vec<u64> = expected_cards
            .into_iter()
            .map(|number| u64::try_from(number).unwrap())
            .collect();
        assert_eq!(cards, expected_cards, "{text:?}");
    }
}

#[test]
fn list_positions_and_literal_rows_keep_routing_in_step_with_drawing() {
    // Without a space after the backtick, @qa isn't a mention even in
    // literal text. The card still counts when this comment closes.
    let comment = "<!--\n| --> <!-- `@qa #62` -->";
    assert_eq!(forge_core::chat::card_refs(comment), [62]);
    assert_eq!(forge_text::card_spans(comment).len(), 1);
    for (text, heard) in [
        (
            "1. item\n    > ```\n> ordinary\n    > @qa #62\n@after",
            true,
        ),
        (
            "1. item\n    > ```\n> ```\n    > ```\n    > @qa #62\n@after",
            true,
        ),
        ("<!--\n| --> <!-- ` @qa #62` -->", true),
        (
            "1. item\n> ordinary\n    > ```\n    > @qa #62\n@after",
            true,
        ),
        (
            "1. item\n> ```\n> code\n> ```\n    > ```\n    > @qa #62\n@after",
            true,
        ),
        ("- [ ] item\n      > ```\n      > @qa #62\n@after", false),
        ("- [x] item\n      > ```\n      > @qa #62\n@after", false),
        ("- [X] item\n      > ```\n      > @qa #62\n@after", false),
        ("| <!--\n`@qa #62`\n-->", false),
        ("> | <!--\n`@qa #62`\n-->", false),
        ("[a]: /url <!--\n`@qa #62`\n-->", false),
        ("[^a]: note <!--\n`@qa #62`\n-->", false),
    ] {
        assert_eq!(
            forge_core::chat::mentions(text).contains(&"qa".into()),
            heard,
            "{text:?}; code {:?}",
            forge_text::code::spans(text)
        );
        assert_eq!(
            forge_text::mention_spans(text)
                .iter()
                .any(|(_, name)| *name == "qa"),
            heard,
            "{text:?}"
        );
        assert_eq!(
            !forge_core::chat::card_refs(text).is_empty(),
            heard,
            "{text:?}"
        );
        assert_eq!(!forge_text::card_spans(text).is_empty(), heard, "{text:?}");
    }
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
async fn an_open_log_cannot_hide_the_card_the_page_supplies() {
    let d = Daemon::start([FakeTurn::text("On it.")]).await;
    let (client, mut notes) = d.watcher().await;
    let export = card(
        &client,
        json!({
            "title": "Export orders", "assignee": { "bot": "developer" }
        }),
    )
    .await;
    let n = export.number;
    let text = format!("@developer take it\n```log\n#999\nfrom projects · #{n}");
    assert_eq!(
        planned(&client, &text).await,
        (format!("#{n}"), vec![("developer".to_string(), Some(n))])
    );
    let posted = post(&client, "all", &text).await;
    assert_eq!(posted.message.channel, format!("#{n}"));
    assert_eq!(posted.runs[0].card, Some(n));
    all_ended(&mut notes, &posted.runs).await;
    assert_eq!(asked_with(&d, "it's your task now").len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_card_its_bot_cant_work_now_is_only_read_and_forge_says_why() {
    let turns = ["One.", "Two.", "Three."].map(FakeTurn::text);
    let mut d = Daemon::start(turns).await;
    d.project_elsewhere("shop").await;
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
    let elsewhere = card(
        &client,
        json!({ "title": "Port", "assignee": developer, "project": "shop" }),
    )
    .await;

    for (card, why) in [
        (&done, "it's done".to_string()),
        (&waiting, format!("it waits for #{}", first.number)),
        (
            &elsewhere,
            "the project `shop` works in the folder `shop`, which isn't linked on this Mac; link \
             it with `pixelbots folder link shop <path>`"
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
    let d = Daemon::start([FakeTurn::text("Card #1 is done.")]).await;
    let (client, mut notes) = d.watcher().await;
    let export = card(
        &client,
        json!({ "title": "Export", "assignee": { "bot": "developer" } }),
    )
    .await;
    assert_eq!(export.number, 1);

    // What a command printed, shared with the bots, names nothing. A bot
    // writing `#1` is listed on the card, and starts nothing.
    shared_output(&client, "abc123 Fix #1 export").await;
    let asked = post(&client, "all", "@developer how's the export?").await;
    event(
        &mut notes,
        "run.completed",
        &format!("run:{}", asked.runs[0].number),
    )
    .await;
    assert_eq!(asked.runs[0].card, None);
    assert_eq!(asked_with(&d, "abc123 Fix #1 export").len(), 1, "it's read");
    assert_eq!(
        asked_with(&d, "Your task or message names these cards"),
        [] as [String; 0]
    );
    assert_eq!(runs(&client).await.len(), 1, "no run from the bot's words");
    let export = shown(&client, 1).await;
    assert_eq!(export.card.column, CardColumn::Backlog);
    assert_eq!(kinds(&export), ["card.created", "card.mentioned"]);
    assert_eq!(export.activity[1].data["by"], "bot:developer");
}

/// Which project a run is for follows from where you write: a card's from
/// its card, the lead's chat (by either name) from the main one, whatever cards the
/// message names. It works in that project's folder, and changes cards on
/// that project's board only.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_is_on_the_project_of_its_place() {
    let move_it = json!({ "card": 2, "column": "review", "reason": "you asked" });
    let moves = || FakeTurn::call("", "move_card", &move_it);
    let turns = [
        moves(),
        FakeTurn::text("It's another project's."),
        FakeTurn::text("Read it."),
        FakeTurn::text("Read it."),
        moves(),
        FakeTurn::text("Moved."),
    ];
    let rules = |f: &std::path::Path| board_rules(f, "lead", "move_card = \"always\"");
    let d = Daemon::start_with(turns, rules).await;
    let folder = || tempfile::tempdir().expect("a folder");
    let (app, shop) = (folder(), folder());
    let app = d.link(app.path()).await;
    let (client, mut notes) = d.watcher().await;
    let there = link_folder(&client, "shop", shop.path()).await.path;
    make_project(&client, "shop", Some("shop")).await;
    for on in [MAIN, "shop"] {
        card(&client, json!({ "title": "Export", "project": on })).await;
    }

    for (channel, text, on, column) in [
        (
            "all",
            "@lead move it\nfrom board · #2",
            MAIN,
            CardColumn::Backlog,
        ),
        ("@lead", "what about #2?", MAIN, CardColumn::Backlog),
        ("#1", "@lead what about #2?", MAIN, CardColumn::Backlog),
        ("#2", "@lead move it", "shop", CardColumn::Review),
    ] {
        // You're told of a project that isn't the main one.
        let asked = json!({ "channel": channel, "text": text });
        let preview: PostPreview = call(&client, method::CHANNEL_PREVIEW, asked).await;
        let told = (on != MAIN).then_some(on);
        assert_eq!(preview.runs[0].project.as_deref(), told, "{channel}");
        let posted = post(&client, channel, text).await;
        let run = &posted.runs[0];
        event(&mut notes, "run.completed", &format!("run:{}", run.number)).await;
        assert_eq!(run.project, on, "{channel}");
        let worked_in = run_detail(&client, run.number).await.workspace;
        let folder = if on == MAIN {
            app.display().to_string()
        } else {
            there.clone()
        };
        assert_eq!(worked_in, Some(folder), "{channel}");
        assert_eq!(shown(&client, 2).await.card.column, column, "{channel}");
    }
}

/// Another bot's mention you said yes to is for the main project too,
/// whatever card it names.
#[tokio::test(flavor = "multi_thread")]
async fn no_words_take_a_run_to_another_project() {
    let turns = ["@developer look at #1", "Looked."].map(FakeTurn::text);
    let d = Daemon::start(turns).await;
    let (client, mut notes) = d.watcher().await;
    make_project(&client, "shop", None).await;
    card(&client, json!({ "title": "Export", "project": "shop" })).await;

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
        all.into_iter().find(|r| r.number == 2)
    })
    .await;
    assert_eq!(
        (led.bot.as_str(), led.project.as_str()),
        ("developer", MAIN)
    );
}
