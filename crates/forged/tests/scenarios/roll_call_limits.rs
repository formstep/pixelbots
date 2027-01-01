//! What a roll call may not do (spec §6.2): it reads and nothing else,
//! whatever its bot's rules allow, and nothing it does waits for you.

use crate::harness::{
    Daemon, MAIN, all_approvals, all_results, approvals, asked, bot_toml, call, developer_leads,
    event, eventually, history, incidents, next_ask, post, resolve, run_detail, run_to_end, runs,
};
use crate::mcp_trust::{next_tools_ask, offered, open_asks, servers_toml, tools};
use crate::roll_calls::{SILENT, all_end, said};
use forge::Client;
use forge_llm::{FakeTurn, LlmError};
use forge_proto::{
    ApprovalKind, BotInfo, CardColumn, CardDetail, CardInfo, FactoryParams, GrantScope,
    Notification, PostPreview, PostResult, RunStatus, method,
};
use serde_json::{Value, json};
use std::path::Path;
use std::time::Duration;
use tokio::sync::mpsc::UnboundedReceiver;

const SKILL: &str = "---\nname: test-design\ndescription: How to design tests.\n---\n# Tests\n";

/// Rules that let developer do everything without asking.
pub(crate) const EVERYTHING: &str = "[context]\nskills = [\"test-design\"]\n\n[permissions]\n\
    commands = [{ rule = \"echo …\", mode = \"always\" },\n\
    { rule = \"forge browser goto …\", mode = \"always\" }]\n\
    files = { read = \"always\", write = \"always\", delete = \"always\" }\n\
    projects = \"ask\"\n\
    bots = \"ask\"\n\
    board = { create_card = \"always\", ready_card = \"always\", comment = \"always\", \
    move_card = \"always\", edit_card = \"always\", propose_brief = \"always\", \
    propose_glossary_term = \"always\", propose_adr = \"always\" }\n\n\
    [[permissions.mcp]]\nserver = \"github\"\nmode = \"always\"";

/// Make [`incidents`] and call the roll in it, whose one bot is developer
/// when it leads ([`developer_leads`]), and wait for its end.
async fn roll_call(
    client: &Client,
    notes: &mut UnboundedReceiver<Notification>,
    text: &str,
) -> PostResult {
    incidents(client).await;
    let posted = post(client, "incidents", text).await;
    assert_eq!(posted.runs.len(), 1);
    assert_eq!(posted.runs[0].mode, "roll_call");
    all_end(notes, &posted).await;
    posted
}

/// How many notes wait for a bot.
async fn notes_waiting(client: &Client) -> u32 {
    let factory = FactoryParams { factory: None };
    let bots: Vec<BotInfo> = client
        .call(method::BOT_LIST, factory)
        .await
        .expect("bot.list");
    bots.iter().map(|b| b.notes).sum()
}

/// Every call that does more than read, each allowed by [`EVERYTHING`].
pub(crate) fn calls_that_do_more() -> Vec<(&'static str, Value)> {
    let card = json!({ "title": "Fix it", "description": "It fails." });
    let ready = json!({ "title": "Fix it", "description": "It fails.", "assignee": "developer",
        "reason": "you asked" });
    let change = json!({ "skill": "test-design", "content": SKILL, "reason": "Better." });
    let brief = json!({ "name": "export", "content": "# Export\n", "reason": "Asked." });
    let term = json!({ "term": "Order", "meaning": "A sale.", "avoid": [], "reason": "Said." });
    let adr = json!({ "name": "one-file", "content": "# One file\n", "reason": "Decided." });
    let bot = json!({ "id": "docs", "name": "Docs", "job": "Writes", "instructions": "Write.",
        "like": "developer" });
    vec![
        ("write_file", json!({ "path": "new.md", "content": "x" })),
        (
            "edit_file",
            json!({ "path": "notes.md", "old_string": "friday", "new_string": "monday" }),
        ),
        ("delete_file", json!({ "path": "notes.md" })),
        ("run_command", json!({ "command": "echo hi" })),
        (
            "run_command",
            json!({ "command": "forge browser goto http://127.0.0.1:9/" }),
        ),
        ("create_card", card),
        ("create_ready_card", ready),
        ("comment_on_card", json!({ "card": 1, "text": "On it." })),
        ("move_card", json!({ "card": 1, "column": "done" })),
        ("edit_card", json!({ "card": 1, "title": "Mine now" })),
        ("propose_new_skill", change.clone()),
        ("propose_skill_change", change),
        ("propose_brief", brief),
        ("propose_glossary_term", term),
        ("propose_adr", adr),
        (
            "propose_project",
            json!({ "name": "export", "instructions": "CSV.", "bots": ["developer"] }),
        ),
        (
            "change_project",
            json!({ "project": MAIN, "instructions": "Mine now." }),
        ),
        ("propose_bot", bot),
        (
            "change_bot",
            json!({ "bot": "lead", "instructions": "Mine now." }),
        ),
        (
            "create_card_in_project",
            json!({ "project": MAIN, "title": "Fix it", "assignee": "developer" }),
        ),
        (
            "move_card_to_project",
            json!({ "card": 1, "project": MAIN }),
        ),
        (
            "save_memory",
            json!({ "text": "Ship on friday.", "why": "It says so." }),
        ),
        ("drop_memory", json!({ "number": 1, "why": "Not friday." })),
        ("judge_memories", json!({ "held": [1] })),
        ("leave_note", json!({ "bot": "lead", "text": "Look." })),
        ("write_kept_file", json!({ "file": "plan.md", "text": "x" })),
        ("remove_kept_file", json!({ "file": "plan.md" })),
        ("ask_bot", json!({ "bot": "lead", "question": "And you?" })),
        (
            "ask_you",
            json!({ "about": "the day", "question": "Ship?" }),
        ),
        ("github__echo", json!({ "text": "hi" })),
    ]
}

#[tokio::test(flavor = "multi_thread")]
async fn a_roll_call_only_reads_whatever_its_bots_rules_allow() {
    let d = Daemon::start_with([], |f| {
        developer_leads(f);
        forge_testkit::write(f, "skills/test-design/SKILL.md", SKILL);
        bot_toml(f, "developer", EVERYTHING);
        tools(f, &[("echo", "Says its arguments back.")]);
        servers_toml(f, "");
    })
    .await;
    let project = d.new_project(&[("notes.md", "Ship on friday.")]).await;
    let (client, mut notes) = d.watcher().await;
    offered(&client).await;
    let (id, _) = next_tools_ask(&client, &mut notes, 0).await;
    resolve(&client, id, GrantScope::Once, None)
        .await
        .expect("OK'd");
    let new = json!({ "title": "Export", "project": MAIN });
    let _: CardInfo = call(&client, method::CARD_CREATE, new).await;

    let calls = calls_that_do_more();
    let turns = calls
        .iter()
        .map(|(tool, args)| FakeTurn::call("", tool, args));
    d.fake.push(turns);
    d.fake.push([
        FakeTurn::call("", "read_file", &json!({ "path": "notes.md" })),
        FakeTurn::call("", "read_skill", &json!({ "skill": "test-design" })),
        FakeTurn::text("We ship on friday."),
    ]);
    roll_call(&client, &mut notes, "@all what's up?").await;

    let first = &d.fake.requests()[0];
    let names: Vec<&str> = first.tools.iter().map(|t| t.name.as_str()).collect();
    let reads = [
        "read_file",
        "list_files",
        "search_files",
        "read_skill",
        "read_knowledge",
        "find_memories",
        "list_kept_files",
        "read_kept_file",
        // developer leads here.
        "factory_overview",
    ];
    assert_eq!(names, reads);
    let last = d.fake.requests().pop().expect("a request");
    let results = crate::harness::tool_results(&last.messages);
    let (refused, read) = results.split_at(calls.len());
    for ((tool, _), told) in calls.iter().zip(refused) {
        let why = "Not run: this is a roll call, which only reads.";
        assert!(told.starts_with(why), "{tool}: {told}");
    }
    assert!(read[0].contains("Ship on friday."), "it reads: {read:?}");
    assert!(read[1].contains("# Tests"), "its skills too: {read:?}");

    // Nothing came of any of it.
    let written = std::fs::read_to_string(project.path().join("notes.md"));
    assert_eq!(written.expect("still there"), "Ship on friday.");
    assert!(!project.path().join("new.md").exists());
    let shown: CardDetail = call(&client, method::CARD_SHOW, json!({ "number": 1 })).await;
    let is = (shown.card.title.as_str(), shown.card.column);
    assert_eq!(is, ("Export", CardColumn::Backlog));
    assert_eq!(crate::harness::history(&client, "#1").await, []);
    let made = d.store().read(|c| forge_store::cards::get(c, 2)).await;
    assert_eq!(made.expect("the store reads"), None, "no second card");
    assert_eq!(approvals(&client).await, [], "nothing waits for you");
    assert_eq!(runs(&client).await.len(), 1, "it asked no bot");
    assert_eq!(notes_waiting(&client).await, 0);
    let files = json!({ "project": MAIN });
    let files: Vec<forge_proto::FileInfo> = call(&client, method::FILE_LIST, files).await;
    assert_eq!(files, [], "no project file");
}

/// The rule for reads, and whether the file is read under it.
const READS: [(&str, bool); 4] = [
    ("read = \"ask\"", false),
    ("write = \"always\"", false),
    ("read = \"never\"", false),
    ("read = \"always\"", true),
];

#[tokio::test(flavor = "multi_thread")]
async fn a_read_its_rules_would_ask_about_is_refused_and_never_asked() {
    for (rule, reads) in READS {
        let d = Daemon::start_with([], |f| {
            developer_leads(f);
            crate::harness::file_permissions(f, "developer", rule);
        })
        .await;
        let _project = d.new_project(&[("notes.md", "Ship on friday.")]).await;
        d.fake.push([
            FakeTurn::call("", "read_file", &json!({ "path": "notes.md" })),
            FakeTurn::text("Fine."),
        ]);
        let (client, mut notes) = d.watcher().await;
        roll_call(&client, &mut notes, "@all what's up?").await;
        let results = all_results(&d);
        assert_eq!(results.len(), 1, "{rule}: {results:?}");
        let read = results[0].contains("Ship on friday.");
        assert_eq!(read, reads, "{rule}: {results:?}");
        if rule.contains("never") {
            assert!(!results[0].contains("have the person asked"), "{results:?}");
        } else if !reads {
            let why = "Not run: your rules have the person asked about this";
            assert!(results[0].starts_with(why), "{rule}: {results:?}");
        }
        assert_eq!(all_approvals(&client).await, [], "{rule}");
        let said = history(&client, "incidents").await;
        assert_eq!(said.len(), 2, "your message and its answer: {said:?}");
    }
}

/// An ordinary run asks you about a server you haven't OK'd as it starts.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_mcp_server_isnt_asked_about_for_a_roll_call() {
    let d = Daemon::start_with([], |f| {
        developer_leads(f);
        tools(f, &[("echo", "Says its arguments back.")]);
        servers_toml(f, "");
        bot_toml(f, "developer", EVERYTHING);
        forge_testkit::write(f, "skills/test-design/SKILL.md", SKILL);
    })
    .await;
    d.fake.push(["Fine.", "Hi."].map(FakeTurn::text));
    let (client, mut notes) = d.watcher().await;
    roll_call(&client, &mut notes, "@all what's up?").await;
    assert_eq!(all_approvals(&client).await, []);

    run_to_end(&client, &mut notes, "@developer hi", "completed").await;
    let open = eventually("the server is asked about", async || {
        let open = open_asks(&client, ApprovalKind::McpTools).await;
        (!open.is_empty()).then_some(open)
    });
    assert_eq!(open.await.len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_note_left_for_a_bot_waits_through_a_roll_call_for_a_run_of_its_own() {
    const NOTE: &str = "The glossary says account now.";
    let d = Daemon::start_with([], developer_leads).await;
    let leave = json!({ "bot": "developer", "text": NOTE });
    d.fake.push([
        FakeTurn::call("", "leave_note", &leave),
        FakeTurn::text("Left."),
        FakeTurn::text(SILENT),
        FakeTurn::text("I'll rename it."),
    ]);
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@lead tell developer", "completed").await;

    roll_call(&client, &mut notes, "@all what's up?").await;
    assert!(!asked(&d, 2).contains(NOTE), "{}", asked(&d, 2));
    assert_eq!(notes_waiting(&client).await, 1);

    run_to_end(&client, &mut notes, "@developer go on", "completed").await;
    assert!(asked(&d, 3).contains(NOTE), "{}", asked(&d, 3));
    assert_eq!(notes_waiting(&client).await, 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_roll_call_that_names_a_card_reads_it_and_never_works_it() {
    let d = Daemon::start_with([FakeTurn::text("It's next.")], developer_leads).await;
    let (client, mut notes) = d.watcher().await;
    let new = json!({ "title": "Export", "assignee": { "bot": "developer" } });
    let _: CardInfo = call(&client, method::CARD_CREATE, new).await;

    let text = "@all how is #1 going?";
    let preview = json!({ "channel": "all", "text": text });
    let preview: PostPreview = call(&client, method::CHANNEL_PREVIEW, preview).await;
    assert_eq!(preview.runs[0].card, None, "the confirm line promises none");
    let posted = roll_call(&client, &mut notes, text).await;

    assert_eq!(posted.runs[0].card, None);
    let shown: CardDetail = call(&client, method::CARD_SHOW, json!({ "number": 1 })).await;
    assert_eq!(shown.card.column, CardColumn::Backlog);
    let given = asked(&d, 0);
    assert!(given.contains("Card #1 is on"), "it reads it: {given}");
    assert!(!given.contains("This run is the card's own"), "{given}");
    let said = history(&client, "incidents").await;
    assert_eq!(said.len(), 2, "no notice about the card: {said:?}");
}

/// What ends a roll call that an ordinary run would wait for you at: it's
/// scripted to `turn` under `toml`, and its error says `why`.
async fn ends_failed(toml: &'static str, turns: Vec<FakeTurn>, why: &str) {
    let d = Daemon::start_with([], |f: &Path| {
        developer_leads(f);
        if !toml.is_empty() {
            bot_toml(f, "developer", toml);
        }
    })
    .await;
    let _project = d.new_project(&[("notes.md", "Ship on friday.")]).await;
    d.fake.push(turns);
    let (client, mut notes) = d.watcher().await;
    let posted = roll_call(&client, &mut notes, "@all what's up?").await;
    let run = run_detail(&client, posted.runs[0].number).await.run;
    assert_eq!(run.status, RunStatus::Failed, "{why}: {run:?}");
    let error = run.error.unwrap_or_default();
    assert!(error.contains(why), "{error}");
    assert_eq!(all_approvals(&client).await, [], "{why}");
    let forge = history(&client, "incidents").await;
    let last = &forge.last().expect("a message").text;
    let line = format!("developer couldn't answer: run #{} says why.", run.number);
    assert_eq!(*last, line, "{why}");
    assert_eq!(forge.len(), 2, "one line, and no notice of its own");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_roll_call_at_a_budget_or_your_usage_limit_ends_and_asks_nothing() {
    let read = || FakeTurn::call("", "read_file", &json!({ "path": "notes.md" }));
    let twice = vec![read(), read(), FakeTurn::text("Fine.")];
    let calls = "[permissions.files]\nread = \"always\"\n[budgets]\ntool_calls = 1";
    ends_failed(calls, twice.clone(), "its tool-call budget (1 call").await;
    let tokens = "[permissions.files]\nread = \"always\"\n[budgets]\ntokens = 10";
    ends_failed(tokens, twice, "its token budget").await;
    let limit = FakeTurn::Fail(LlmError::RateLimited { retry_after: None });
    ends_failed("", vec![limit], "your Claude usage limit is reached").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_roll_call_whose_claude_code_says_nothing_ends_and_you_arent_told_to_wait() {
    let mut d = Daemon::start_with([], developer_leads).await;
    d.starts_within = Duration::from_millis(300);
    d.session_env = vec![("FORGE_FAKE_HOLD".into(), "frozen".into())];
    d.restart().await;
    let (client, mut notes) = d.watcher().await;
    let posted = roll_call(&client, &mut notes, "@all what's up?").await;
    let run = run_detail(&client, posted.runs[0].number).await.run;
    assert_eq!(run.status, RunStatus::Failed);
    let error = run.error.unwrap_or_default();
    assert!(error.contains("has said nothing"), "{error}");
    assert!(d.noticed.try_recv().is_err(), "no notification");
    let forge = history(&client, "incidents").await;
    let last = &forge.last().expect("a message").text;
    assert_eq!(*last, "developer couldn't answer: run #1 says why.");
    assert_eq!(forge.len(), 2, "{forge:?}");
}

/// In an ordinary run each of these is a request, a Waiting item and what
/// a routine starts from.
#[tokio::test(flavor = "multi_thread")]
async fn the_names_a_roll_call_writes_are_text() {
    let d = Daemon::start_with([], |f| crate::roll_calls::bot(f, "qa")).await;
    let mentions = "@developer and @lead: look. @you decide, @onur too.";
    d.fake.push_for("qa", [FakeTurn::text(mentions)]);
    for name in ["Lead", "Developer"] {
        d.fake.push_for(name, [FakeTurn::text(SILENT)]);
    }
    let (client, mut notes) = d.watcher().await;
    let posted = post(&client, "all", "@all what's up?").await;
    all_end(&mut notes, &posted).await;
    assert_eq!(said(&client).await, [format!("qa: {mentions}")]);
    assert_eq!(all_approvals(&client).await, []);
    assert_eq!(runs(&client).await.len(), 3);

    // The same words from an ordinary run do ask.
    d.fake.push_for("qa", [FakeTurn::text(mentions)]);
    let posted = post(&client, "all", "@qa what's up?").await;
    let number = posted.runs[0].number;
    event(&mut notes, "run.completed", &format!("run:{number}")).await;
    assert_eq!(approvals(&client).await.len(), 3);
}

/// An ask left by an ordinary run isn't answered or closed by a roll call.
#[tokio::test(flavor = "multi_thread")]
async fn a_roll_call_beside_a_run_that_asks_leaves_its_ask_open() {
    let d = Daemon::start_with([], developer_leads).await;
    let _project = d.new_project(&[]).await;
    d.fake.push([
        crate::harness::command("cargo test"),
        FakeTurn::text("The tests wait for your OK."),
    ]);
    let (client, mut notes) = d.watcher().await;
    post(&client, "all", "@developer test it").await;
    let id = next_ask(&mut notes).await;
    roll_call(&client, &mut notes, "@all what's up?").await;
    let open: Vec<u64> = approvals(&client).await.iter().map(|a| a.id).collect();
    assert_eq!(open, [id]);
    let told = asked(&d, 1);
    assert!(
        told.contains("developer asks to run `cargo test`"),
        "{told}"
    );
}
