//! Mentioning you (spec §6.2): a bot that writes `@you`, or your handle,
//! puts what it said in Waiting, once per run, and starts nothing; your
//! handle is yours to set on this Mac, and a bot's session can't.

use crate::harness::{
    Daemon, approval, approvals, bot_toml, event, history, post, reload, resolve, run_detail, runs,
    saying,
};
use forge::Client;
use forge_llm::FakeTurn;
use forge_proto::{
    ApprovalStatus, Ask, GrantScope, MeInfo, MeSetParams, MentionAsk, RpcError, code, method,
};

/// A daemon whose developer may run `echo`, in a linked project.
async fn daemon(turns: Vec<FakeTurn>) -> (Daemon, tempfile::TempDir) {
    let d = Daemon::start_with(turns, |f| {
        bot_toml(
            f,
            "developer",
            "[permissions]\ncommands = [{ rule = \"echo …\", mode = \"always\" }]\n",
        );
    })
    .await;
    let dir = d.new_project(&[]).await;
    (d, dir)
}

/// The mentions waiting on you, newest first.
async fn mentions(client: &Client) -> Vec<(u64, MentionAsk)> {
    let asks = approvals(client).await;
    asks.into_iter()
        .filter_map(|a| match a.ask {
            Ask::Mention(m) => Some((a.id, m)),
            _ => None,
        })
        .collect()
}

async fn set(client: &Client, handle: Option<&str>) -> Result<MeInfo, RpcError> {
    client
        .call(
            method::ME_SET,
            MeSetParams {
                handle: handle.map(String::from),
            },
        )
        .await
        .map_err(|e| match e {
            forge::ClientError::Rpc(rpc) => rpc,
            other => panic!("forged went away: {other}"),
        })
}

async fn handle(client: &Client) -> Option<String> {
    let me: MeInfo = client.call(method::ME_GET, ()).await.expect("me.get");
    me.handle
}

/// Post `text` in the lead's chat and wait for its run to end as completed.
async fn run(
    client: &Client,
    notes: &mut tokio::sync::mpsc::UnboundedReceiver<forge_proto::Notification>,
    text: &str,
) -> u64 {
    let number = post(client, "all", text).await.runs[0].number;
    event(notes, "run.completed", &format!("run:{number}")).await;
    number
}

/// The TUI marks your name exactly where forged reads a mention: its copy
/// of the rule (it depends on forge-proto only) says what forge-core's
/// does, on every case either refuses.
#[test]
fn the_tui_marks_the_mentions_forged_reads() {
    let texts = [
        "@you, (@onur) and @you. again",
        "me@you @1st @You @ you @-x @",
        "@domain-expert- @a--b- @qa2 @qa_x @qaé @@you",
        "é @you ünï\t@you\n@you! (@you",
        "\"@you\" [@you] x.@you `@you` \u{3000}@you",
        "**@you**, _@onur_ (~~@qa~~) a**@lead** \"*@one*\" **@**two",
        "`a @you` @onur ``b ` @qa`` ` @lead\n````\n```\n@one\n````\n@two\n~~~\n@three",
        "> ```\n> @you\n@onur\n```\n@qa",
        "@Travis, @QA and @qaTwo- @Éric @TRAVIS",
        "",
    ];
    for text in texts {
        let mut names: Vec<String> = Vec::new();
        for (at, name) in forge::mentions::mentions(text) {
            assert_eq!(text[at], format!("@{name}"), "{text:?}");
            if !names.iter().any(|n| n == name) {
                names.push(name.into());
            }
        }
        assert_eq!(names, forge_core::chat::mentions(text), "{text:?}");
    }
}

/// Nor does it say another bot is called than the one forged asks, on every
/// case either refuses.
#[test]
fn the_tui_reads_whom_a_name_calls_as_forged_does() {
    let named = [
        ("lead", "Travis"),
        ("qa", "QA"),
        ("one", "Twin"),
        ("two", "twin"),
        ("three", "QA"),
        ("four", "Lead"),
        ("five", "You"),
        ("six", "All"),
        ("seven", "Forge"),
        ("eight", "Onur"),
        ("nine", "Domain expert"),
        ("ten", "Ten"),
    ];
    let dir = forge_testkit::temp_factory();
    std::fs::remove_dir_all(dir.path().join("bots")).expect("other bots");
    for (id, name) in named {
        let toml = format!("[bot]\nid = \"{id}\"\nname = \"{name}\"\n");
        forge_testkit::write(dir.path(), &format!("bots/{id}/bot.toml"), &toml);
        forge_testkit::write(dir.path(), &format!("bots/{id}/system.md"), "Work.");
    }
    let factory = forge_core::config::load_factory(dir.path()).expect("a factory");
    let bots = named.map(|(id, name)| forge_proto::BotInfo {
        id: id.into(),
        name: name.into(),
        description: String::new(),
        face: forge_proto::Face { shape: 0, hue: 0 },
        status: forge_proto::BotStatus::Idle,
        run: None,
        card: None,
        notes: 0,
    });
    for (word, calls) in [
        ("lead", Some("lead")),
        ("Lead", None),
        ("TRAVIS", Some("lead")),
        ("qa", Some("qa")),
        ("Qa", None),
        ("twin", None),
        ("You", None),
        ("you", None),
        ("ALL", None),
        ("Forge", None),
        ("onur", None),
        ("Onur", None),
        ("Domain", None),
        ("TEN", Some("ten")),
        ("nobody", None),
    ] {
        let you = |name: &str| ["you", "onur"].contains(&name);
        let forged = factory
            .team()
            .called(word, you)
            .map(forge_core::Slug::as_str);
        assert_eq!(forged, calls, "{word}");
        let tui = forge::mentions::called(word, &bots, Some("onur"));
        assert_eq!(tui, calls, "{word}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bot_that_mentions_you_puts_it_in_waiting_once_and_goes_on() {
    let (d, _project) = daemon(vec![
        saying("@you, which export format do you want?"),
        saying("Asking @you again."),
        FakeTurn::text("Done; CSV for now."),
    ])
    .await;
    let (client, mut notes) = d.watcher().await;
    let number = run(&client, &mut notes, "@developer export orders").await;

    // The run didn't wait for you: it ran its commands and ended.
    let detail = run_detail(&client, number).await;
    assert_eq!(detail.run.status, forge_proto::RunStatus::Completed);
    let waiting = mentions(&client).await;
    assert_eq!(waiting.len(), 1, "once per run: {waiting:?}");
    let (id, ask) = &waiting[0];
    assert_eq!(
        (ask.bot.as_str(), ask.channel.as_str(), ask.run),
        ("developer", "all", i64::try_from(number).unwrap())
    );
    assert_eq!(ask.text, "@you, which export format do you want?");

    // It says which message that is, and is of the same time.
    let said = history(&client, "all").await;
    let asked = approval(&client, *id).await;
    let message = said.iter().find(|m| m.text == ask.text).expect("said");
    assert_eq!(ask.message.as_ref(), Some(&message.id));
    assert_eq!(asked.created_at_ms, message.ts_ms);

    // Its notice is about no run, so a client following the run reads on.
    let notice = said
        .iter()
        .find(|m| m.author == "forge" && m.text.contains("developer mentioned you"))
        .expect("a notice");
    assert_eq!(notice.run_id, None);
    assert!(
        said.iter()
            .any(|m| m.author == "developer" && m.text == "Done; CSV for now."),
        "the run's last reply came after it"
    );

    // Seen: it leaves Waiting, and nothing starts.
    let before = runs(&client).await.len();
    let seen = resolve(&client, *id, GrantScope::Once, None)
        .await
        .expect("seen");
    assert_eq!(seen.status, ApprovalStatus::Approved);
    assert!(mentions(&client).await.is_empty());
    assert_eq!(runs(&client).await.len(), before, "no run started");
}

/// A drawing or a quoted message that shows a name isn't a request for work.
#[tokio::test(flavor = "multi_thread")]
async fn a_bot_that_shows_names_in_code_puts_nothing_in_waiting() {
    let shows = "In the chat with `ask @lead and @you`:\n```\n@lead @you\n```\nThat's it.";
    let (d, _project) = daemon(vec![
        FakeTurn::text(shows),
        FakeTurn::text("**@you**, look."),
    ])
    .await;
    let (client, mut notes) = d.watcher().await;
    run(&client, &mut notes, "@developer how does it look?").await;
    assert!(approvals(&client).await.is_empty());
    assert_eq!(runs(&client).await.len(), 1);

    run(&client, &mut notes, "@developer and now?").await;
    assert_eq!(mentions(&client).await.len(), 1, "in bold it asks you");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_mention_is_answered_seen_or_dismissed_and_nothing_else() {
    let (d, _project) = daemon(vec![
        FakeTurn::text("@you look at this."),
        FakeTurn::text("@you and this."),
    ])
    .await;
    let (client, mut notes) = d.watcher().await;
    run(&client, &mut notes, "@developer one").await;
    let (id, _) = mentions(&client).await[0].clone();

    for scope in [GrantScope::Run, GrantScope::Mac, GrantScope::Team] {
        let refused = resolve(&client, id, scope, None)
            .await
            .expect_err("only once or deny");
        assert_eq!(refused.code, code::CONFLICT, "{}", refused.message);
        assert_eq!(
            refused.message,
            "a mention ask is answered `once` (seen) or `deny` (dismiss it)"
        );
    }
    let refused = resolve(&client, id, GrantScope::Once, Some("rm -rf /"))
        .await
        .expect_err("nothing to edit");
    assert_eq!(refused.code, code::INVALID_PARAMS, "{}", refused.message);

    let dismissed = resolve(&client, id, GrantScope::Deny, None)
        .await
        .expect("dismissed");
    assert_eq!(dismissed.status, ApprovalStatus::Rejected);
    let again = resolve(&client, id, GrantScope::Once, None)
        .await
        .expect_err("already answered");
    assert_eq!(again.code, code::CONFLICT);

    // Another run mentioning you is another item.
    run(&client, &mut notes, "@developer two").await;
    assert_eq!(mentions(&client).await.len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn your_handle_reaches_you_unless_a_bot_has_it() {
    let (d, _project) = daemon(vec![
        FakeTurn::text("Thanks @onur."),
        FakeTurn::text("Thanks @onur."),
        FakeTurn::text("Thanks @reviewer."),
    ])
    .await;
    let (client, mut notes) = d.watcher().await;

    // No handle yet: `@onur` is nobody.
    run(&client, &mut notes, "@developer one").await;
    assert!(mentions(&client).await.is_empty());

    set(&client, Some("onur")).await.expect("set");
    run(&client, &mut notes, "@developer two").await;
    assert_eq!(mentions(&client).await.len(), 1, "your handle reaches you");

    // A bot that arrives with your handle as its id has it: a mention is
    // the bot's then (and `@you` still reaches you).
    set(&client, Some("reviewer")).await.expect("set");
    let f = d.factory_path();
    forge_testkit::write(
        f,
        "bots/reviewer/bot.toml",
        "[bot]\nid = \"reviewer\"\nname = \"Reviewer\"\n",
    );
    forge_testkit::write(f, "bots/reviewer/system.md", "Review.\n");
    reload(&client).await;
    let ask =
        crate::harness::next_ask_of(&client, &mut notes, forge_proto::ApprovalKind::Trust).await;
    resolve(&client, ask.id, GrantScope::Once, None)
        .await
        .expect("trusted");
    run(&client, &mut notes, "@developer three").await;
    assert_eq!(mentions(&client).await.len(), 1, "the bot's, not yours");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_handle_that_isnt_yours_to_take_is_refused() {
    let d = Daemon::start([]).await;
    let client = d.client().await;
    for (bad, code, says) in [
        (
            "Onur H.",
            code::INVALID_PARAMS,
            "a handle is lowercase letters",
        ),
        ("you", code::INVALID_PARAMS, "`@you` already means you"),
        ("forge", code::INVALID_PARAMS, "`forge` is Forge's own name"),
        (
            "all",
            code::INVALID_PARAMS,
            "`@all` asks every bot in a chat",
        ),
        (
            "developer",
            code::CONFLICT,
            "`developer` is a bot in the factory",
        ),
    ] {
        let refused = set(&client, Some(bad)).await.expect_err(bad);
        assert_eq!(refused.code, code, "{bad}: {}", refused.message);
        assert!(
            refused.message.starts_with(says),
            "{bad}: {}",
            refused.message
        );
    }
    assert_eq!(handle(&client).await, None, "nothing kept");

    set(&client, Some("onur")).await.expect("set");
    assert_eq!(handle(&client).await.as_deref(), Some("onur"));
    set(&client, None).await.expect("cleared");
    assert_eq!(handle(&client).await, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn your_handle_outlives_a_new_factory_and_a_restart() {
    let mut d = Daemon::start([]).await;
    let client = d.client().await;
    set(&client, Some("onur")).await.expect("set");
    let folder = tempfile::tempdir().expect("a folder");
    let _: forge_proto::FactorySummary = client
        .call(
            method::FACTORY_INIT,
            forge_proto::InitParams {
                path: folder.path().join("second").to_string_lossy().into_owned(),
                id: "second".into(),
                name: "Second".into(),
                model: None,
                folder: None,
            },
        )
        .await
        .expect("factory.init");
    assert_eq!(handle(&client).await.as_deref(), Some("onur"));
    // It has its lead, and no other bot yet.
    let of = serde_json::json!({ "factory": "second" });
    let bots: Vec<forge_proto::BotInfo> = client.call(method::BOT_LIST, of).await.expect("listed");
    let bots: Vec<_> = bots.iter().map(|b| (&*b.id, &*b.name)).collect();
    assert_eq!(bots, [("lead", "Lead")]);
    d.restart().await;
    let client = d.client().await;
    assert_eq!(handle(&client).await.as_deref(), Some("onur"));
}

#[tokio::test(flavor = "multi_thread")]
async fn you_mentioning_yourself_starts_no_run_of_its_own() {
    let d = Daemon::start([FakeTurn::text("Noted.")]).await;
    let client = d.client().await;
    set(&client, Some("onur")).await.expect("set");
    let preview: forge_proto::PostPreview = client
        .call(
            method::CHANNEL_PREVIEW,
            forge_proto::PostParams {
                factory: None,
                channel: "all".into(),
                text: "@you and @onur: remember the export".into(),
            },
        )
        .await
        .expect("channel.preview");
    assert!(!preview.mentioned, "nothing to confirm");
    let posted = post(&client, "all", "@you and @onur: remember the export").await;
    assert!(posted.unknown_mentions.is_empty(), "you aren't a stranger");
    let bots: Vec<&str> = posted.runs.iter().map(|r| r.bot.as_str()).collect();
    assert!(
        bots.is_empty(),
        "a note to yourself starts nothing: {bots:?}"
    );
}
