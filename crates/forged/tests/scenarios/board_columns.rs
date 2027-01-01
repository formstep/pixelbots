//! Boards that name their own columns (spec §4.4, §10.1, ADR 39), which
//! their project keeps: what a card does in one goes by what it acts as,
//! and everything that names one, you, a bot or a routine, names the
//! board's own.

use crate::harness::{
    self, Daemon, MAC, MAIN, all_approvals, approval, approvals, board_rules, call, last_results,
    make_project, next_ask, permission, post, refusal, reload, resolve, run_detail, run_to_end,
    runs,
};
use crate::move_cards::{card, done, moving, started_by, yours};
use crate::routines::{self, MANY_LOOKS};
use forge::client::Client;
use forge_llm::FakeTurn;
use forge_proto::{
    ApprovalInfo, Ask, AskTarget, BoardInfo, BoardSummary, CardColumn, CardDetail, CardInfo,
    ColumnInfo, GrantScope, ProjectInfo, Starts, code, method,
};
use serde_json::{Value, json};

/// Columns of a board's own, on one line: one between its first three and
/// its last is `fourth`, a name and what it acts as.
fn line(fourth: &str) -> String {
    format!("Found=backlog,Draft it=ready,To send=in_progress,{fourth},Declined=done:closed")
}

pub const SENT: &str = "Sent=review";

/// Say `columns` are the main project's board's, on one line.
async fn change_columns(client: &Client, columns: &str) {
    let change = json!({ "name": MAIN, "columns": columns });
    let _: ProjectInfo = call(client, method::PROJECT_CHANGE, change).await;
}

/// Give the main project's board columns of its own, with `fourth`.
pub async fn own_columns(client: &Client, fourth: &str) {
    change_columns(client, &line(fourth)).await;
}

/// A daemon whose main project works in a new folder, on a board with
/// columns of its own; lead's rules for boards are `rules`.
async fn start(
    turns: impl IntoIterator<Item = FakeTurn>,
    fourth: &str,
    rules: &str,
) -> (Daemon, tempfile::TempDir) {
    let (d, dir) = Daemon::start_in_app(turns, |f| board_rules(f, "lead", rules)).await;
    own_columns(&d.client().await, fourth).await;
    (d, dir)
}

/// A routine that starts `bot` on a card that comes into `column` of the
/// main project's board.
pub fn into(bot: &str, column: &str) -> String {
    format!(
        "[trigger]\non = \"card\"\nproject = \"{MAIN}\"\nevents = [\"moved\"]\ncolumn = \
         \"{column}\"\n\n[action]\nbot = \"{bot}\"\ninstruction = \"Take it from here.\"\n"
    )
}

fn column(id: &str, name: &str, acts_as: CardColumn) -> ColumnInfo {
    ColumnInfo {
        id: id.into(),
        name: name.into(),
        acts_as,
    }
}

/// You move card `n` to the column `to`.
async fn move_to(client: &Client, n: u64, to: &str) -> CardInfo {
    let version = card(client, n).await.version;
    let params = json!({ "number": n, "version": version, "column": to });
    call(client, method::CARD_MOVE, params).await
}

#[tokio::test(flavor = "multi_thread")]
async fn a_board_shows_its_own_columns_and_you_move_cards_by_their_ids() {
    let (d, _dir) = start([], SENT, "").await;
    let client = d.client().await;
    let made = yours(&client, "Ask Ada", json!({})).await;
    assert_eq!(
        (made.column, made.place().column),
        (
            CardColumn::Backlog,
            column("found", "Found", CardColumn::Backlog)
        )
    );
    let to_send = move_to(&client, 1, "to-send").await;
    assert_eq!(
        (to_send.column, to_send.place().column),
        (
            CardColumn::InProgress,
            column("to-send", "To send", CardColumn::InProgress)
        )
    );
    let declined = yours(&client, "Ask Bo", json!({ "column": "closed" })).await;
    assert_eq!(declined.column, CardColumn::Done);

    let board: BoardInfo = call(&client, method::BOARD_SHOW, json!({ "project": MAIN })).await;
    let shown: Vec<(&str, &[Starts])> = board
        .columns
        .iter()
        .map(|c| (c.column.name.as_str(), c.starts.as_slice()))
        .collect();
    assert_eq!(
        shown,
        [
            ("Found", [].as_slice()),
            ("Draft it", &[Starts::ItsBot]),
            ("To send", &[]),
            ("Sent", &[]),
            ("Declined", &[]),
        ]
    );
    let boards: Vec<BoardSummary> = call(&client, method::BOARD_LIST, json!({})).await;
    let app = boards.iter().find(|b| b.project == MAIN);
    let app = app.expect("its board");
    let counts: Vec<u64> = app.cards.iter().map(|c| c.cards).collect();
    assert_eq!((counts, &app.numbers), (vec![0, 0, 1, 0, 1], &vec![1, 2]));
    // What it says it did names the board's columns.
    let shown: CardDetail = call(&client, method::CARD_SHOW, json!({ "number": 1 })).await;
    assert_eq!(shown.columns.len(), 5);
    let moved = shown.activity.iter().find(|e| e.kind == "card.moved");
    let moved = &moved.expect("its move").data;
    assert_eq!(
        (&moved["from_id"], &moved["to_id"]),
        (&json!("found"), &json!("to-send"))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_column_the_board_doesnt_have_is_refused_with_those_it_has() {
    let (d, _dir) = start([], SENT, "").await;
    let client = d.client().await;
    let before = yours(&client, "Ask Ada", json!({})).await;
    // The five are only another board's; so is a name for an id.
    for to in [
        "backlog",
        "ready",
        "in-progress",
        "done",
        "Sent",
        "To send",
        "archive",
        "",
    ] {
        for (method, params) in [
            (
                method::CARD_MOVE,
                json!({ "number": 1, "version": before.version, "column": to }),
            ),
            (
                method::CARD_CREATE,
                json!({ "project": MAIN, "title": "Ask Bo", "column": to }),
            ),
        ] {
            let (code, why) = refusal(&client, method, params).await;
            assert_eq!(code, code::INVALID_PARAMS, "{to}: {why}");
            assert!(
                why.contains("found, draft-it, to-send, sent, closed"),
                "{to}: {why}"
            );
        }
    }
    let board: BoardInfo = call(&client, method::BOARD_SHOW, json!({ "project": MAIN })).await;
    assert_eq!(board.cards, [before], "nothing was written");
}

/// As `pixelbots card move 1 in-progress` has it.
#[tokio::test(flavor = "multi_thread")]
async fn you_may_type_in_progress_with_a_dash() {
    let (d, _dir) = Daemon::start_in_app([], |_| {}).await;
    let client = d.client().await;
    yours(&client, "Ask Ada", json!({})).await;
    let moved = move_to(&client, 1, "in-progress").await;
    assert_eq!(moved.place(), CardColumn::InProgress.into());
}

/// The whole way of a card: a bot of a routine takes it from one of the
/// board's columns, one that Forge starts for it lands in the board's first
/// that acts as in progress.
#[tokio::test(flavor = "multi_thread")]
async fn a_card_starts_what_waits_in_its_column_and_nothing_of_the_others() {
    let posting = into("lead", "posting");
    let turns = ["Sent it.", "Drafted."].map(FakeTurn::text);
    // Until the board has the column its routine waits in, the factory
    // can't be used, and giving it is what's still possible.
    let d = Daemon::start_with(turns, routines::with(MAC, &[("sender", &posting)])).await;
    let dir = routines::project();
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    let (_, why) = refusal(&client, method::ROUTINE_LIST, json!({})).await;
    assert!(why.contains("posting"), "{why}");
    own_columns(&client, "Posting=in_progress").await;
    let taken = json!({ "name": MAIN, "columns": line(SENT) });
    let (code, why) = refusal(&client, method::PROJECT_CHANGE, taken).await;
    assert_eq!(code, code::CONFLICT, "{why}");
    assert!(why.contains("posting"), "a routine waits there: {why}");
    routines::looked(&d).await;
    yours(&client, "Ask Ada", json!({})).await;
    // Another that acts as in progress isn't the one it waits in.
    move_to(&client, 1, "to-send").await;
    move_to(&client, 1, "posting").await;
    let run = routines::started(&client, &mut notes, "sender").await;
    assert_eq!(
        (run.bot.as_str(), run.status.as_str()),
        ("lead", "completed")
    );
    tokio::time::sleep(MANY_LOOKS).await;
    assert_eq!(runs(&client).await.len(), 1, "only for the one it names");

    let board: BoardInfo = call(&client, method::BOARD_SHOW, json!({ "project": MAIN })).await;
    let starts: Vec<&[Starts]> = board.columns.iter().map(|c| c.starts.as_slice()).collect();
    let lead = [Starts::Bot("lead".into())];
    assert_eq!(starts[1..4], [[Starts::ItsBot].as_slice(), &[], &lead]);
    let place = card(&client, 1).await.place();
    assert_eq!((place.starts.as_slice(), place.off.len()), (&lead[..], 0));
    // The board of every project says it only while it's so in each: not
    // of this one's second column in progress, nor beside another project.
    let every = async || {
        let all: BoardInfo = call(&client, method::BOARD_SHOW, json!({ "project": "all" })).await;
        let starts = all.columns.iter().map(|c| c.starts.clone());
        (starts.collect::<Vec<_>>(), all.cards[0].place())
    };
    let its_bot = [vec![], vec![Starts::ItsBot], vec![], vec![], vec![]];
    let (starts, of_the_card) = every().await;
    assert_eq!(starts, its_bot);
    assert_eq!(of_the_card.column, CardColumn::InProgress.into());
    assert_eq!(of_the_card.starts, lead, "what its own column starts");

    // Off, it starts nothing and is named; paused with the rest, neither.
    let sender = json!({ "name": "sender" });
    let _: Value = call(&client, method::ROUTINE_DISABLE, sender.clone()).await;
    let place = card(&client, 1).await.place();
    assert_eq!((place.starts, place.off), (vec![], vec!["sender".into()]));
    let elsewhere: BoardInfo = call(&client, method::BOARD_SHOW, json!({ "project": MAIN })).await;
    let named = elsewhere.columns.iter().filter(|c| !c.off.is_empty());
    assert_eq!(named.count(), 1, "only where it waits");
    let _: Value = call(&client, method::ROUTINE_ENABLE, sender).await;
    let _: Value = call(&client, method::ROUTINE_PAUSE_ALL, json!({})).await;
    let place = card(&client, 1).await.place();
    assert_eq!((place.starts, place.off), (vec![], vec![]), "all paused");

    let theirs = json!({ "assignee": { "bot": "developer" } });
    yours(&client, "Ask Bo", theirs).await;
    move_to(&client, 2, "draft-it").await;
    let started = started_by(&client, 2).await;
    let said = harness::history(&client, "#2").await;
    let told = "card #2 came into Draft it: developer works on it";
    assert!(said.iter().any(|m| m.text.contains(told)), "{said:?}");
    assert_eq!(run_detail(&client, started).await.run.bot, "developer");
    let moved = card(&client, 2).await;
    assert_eq!(
        moved.place().column,
        column("to-send", "To send", CardColumn::InProgress),
        "the first that acts as in progress"
    );
}

/// Between two columns that both act as done, a card is as done as it was:
/// what waits for it started when it first was.
#[tokio::test(flavor = "multi_thread")]
async fn a_card_moved_between_two_done_columns_starts_nothing_again() {
    let turns = ["Built.", "Again."].map(FakeTurn::text);
    let (d, _dir) = start(turns, "Customer=done", "").await;
    let client = d.client().await;
    yours(&client, "First", json!({})).await;
    yours(
        &client,
        "Second",
        json!({ "assignee": { "bot": "developer" }, "blocked_by": [1], "column": "draft-it" }),
    )
    .await;
    move_to(&client, 1, "customer").await;
    started_by(&client, 2).await;
    crate::move_cards::completed(&client, 1).await;
    // Back where it would start, were #1 to be done anew.
    move_to(&client, 1, "closed").await;
    tokio::time::sleep(MANY_LOOKS).await;
    assert_eq!(runs(&client).await.len(), 1);
}

/// A bot names the columns of its run's board, is told which there are when
/// it names another, and is asked about by their names; the ask is by what
/// the column acts as.
#[tokio::test(flavor = "multi_thread")]
async fn a_bot_moves_a_card_by_the_boards_own_columns() {
    let turns = [
        moving(1, "review"),
        moving(1, "sent"),
        moving(1, "draft-it"),
        done(),
    ];
    let rules = "move_card = \"ask\"\nready_card = \"ask\"";
    let (d, _dir) = start(turns, SENT, rules).await;
    let (client, mut notes) = d.watcher().await;
    yours(
        &client,
        "Ask Ada",
        json!({ "assignee": { "bot": "developer" } }),
    )
    .await;
    let run = post(&client, "all", "@lead send #1").await.runs[0].number;

    let to_sent = next_ask(&mut notes).await;
    let shown = approval(&client, to_sent).await;
    let ask = permission(&shown);
    let AskTarget::Move(asked) = &ask.target else {
        panic!("{shown:?}");
    };
    assert_eq!(
        (&asked.from, &asked.to),
        (
            &column("found", "Found", CardColumn::Backlog),
            &column("sent", "Sent", CardColumn::Review)
        )
    );
    assert!(!asked.is_yours());
    resolve(&client, to_sent, GrantScope::Once, None)
        .await
        .expect("yes");

    let to_draft = next_ask(&mut notes).await;
    let shown = approval(&client, to_draft).await;
    let AskTarget::Move(asked) = &permission(&shown).target else {
        panic!("{shown:?}");
    };
    assert_eq!(asked.to, column("draft-it", "Draft it", CardColumn::Ready));
    assert!(asked.is_yours(), "it acts as Ready");
    resolve(&client, to_draft, GrantScope::Deny, None)
        .await
        .expect("no");
    crate::move_cards::completed(&client, run).await;

    let results = last_results(&d);
    assert_eq!(
        results[0],
        "There's no column `review` on project `test-factory`'s board: name one of found, \
         draft-it, to-send, sent, closed. Nothing was written."
    );
    assert!(results[1].contains("from Found to Sent"), "{results:#?}");
    assert_eq!(all_approvals(&client).await.len(), 2, "none for the first");
    assert_eq!(
        card(&client, 1).await.place().column,
        column("sent", "Sent", CardColumn::Review)
    );
}

/// A run that you didn't ask for can't start work by a column's other name.
#[tokio::test(flavor = "multi_thread")]
async fn a_bot_nobody_asked_moves_no_card_into_a_column_that_acts_as_ready() {
    let turns = [moving(1, "draft-it"), moving(1, "closed"), done()];
    let rules = "move_card = \"always\"\nready_card = \"always\"";
    let sent = into("lead", "sent");
    let d = Daemon::start_with(turns, |f| {
        routines::with(MAC, &[("sent", &sent)])(f);
        board_rules(f, "lead", rules);
    })
    .await;
    let dir = routines::project();
    d.link(dir.path()).await;
    let (client, mut notes) = d.watcher().await;
    own_columns(&client, SENT).await;
    routines::looked(&d).await;
    let theirs = json!({ "assignee": { "bot": "developer" } });
    yours(&client, "Ask Ada", theirs.clone()).await;
    let mut waiting = theirs;
    waiting["blocked_by"] = json!([1]);
    waiting["column"] = "draft-it".into();
    yours(&client, "Ask Bo", waiting).await;
    move_to(&client, 1, "sent").await;
    let run = routines::started(&client, &mut notes, "sent").await;
    assert_eq!(run.status.as_str(), "completed", "{run:?}");
    let results = last_results(&d);
    assert_eq!(results.len(), 2, "{results:#?}");
    for result in &results {
        assert!(result.contains("Nothing was written"), "{result}");
    }
    assert_eq!(card(&client, 1).await.place().column.id, "sent");
    assert_eq!(runs(&client).await.len(), 1, "no work started");
    assert!(all_approvals(&client).await.is_empty(), "nothing was asked");
}

/// Columns say where a card starts work, and no file does any more (spec
/// §8.6): a `boards.toml` from outside Forge changes no board, trusted or
/// not. The factory is refused with it, and says the command that gives
/// each board the columns it named; run as printed, it does.
#[tokio::test(flavor = "multi_thread")]
async fn a_boards_toml_changes_no_board_and_its_command_gives_the_columns() {
    let (d, _dir) = Daemon::start_in_app([], |_| {}).await;
    let client = d.client().await;
    make_project(&client, "shop", Some("app")).await;
    let before = yours(&client, "Ask Ada", json!({ "column": "review" })).await;
    let columns = "columns = [\n{ name = \"Found\", as = \"backlog\" },\n\
                   { name = \"Draft it, now\", as = \"ready\" },\n\
                   { name = \"Ada's turn\", as = \"in_progress\" },\n\
                   { name = \"Sent\", as = \"ready_not\" },\n\
                   { name = \"Declined\", as = \"done\", id = \"closed\" },\n]\n"
        .replace("ready_not", "review");
    let text = format!("[[board]]\n{columns}\n[[board]]\nproject = \"shop\"\n{columns}");
    let file = d.factory_path().join("boards.toml");
    std::fs::write(&file, text).expect("write");
    let refused = async || {
        let loaded = client.call::<_, Value>(method::FACTORY_RELOAD, json!({}));
        let issues = harness::rpc(loaded.await.expect_err("refused")).data;
        let issues = issues.expect("what's wrong");
        assert_eq!(issues.as_array().map(Vec::len), Some(1), "{issues}");
        issues[0]["message"].as_str().expect("why").to_string()
    };
    let why = refused().await;
    let names = async |project: &str| {
        let shown: BoardInfo =
            call(&client, method::BOARD_SHOW, json!({ "project": project })).await;
        let columns = shown.columns.into_iter().map(|c| c.column);
        columns
            .map(|c| (c.id, c.name, c.acts_as))
            .collect::<Vec<_>>()
    };
    let trust = |a: &&ApprovalInfo| matches!(&a.ask, Ask::Trust(t) if t.path == "boards.toml");
    let waiting = approvals(&client).await;
    let ask = waiting.iter().find(trust).expect("the ask").id;
    resolve(&client, ask, GrantScope::Once, None)
        .await
        .expect("trusted");
    assert_eq!(refused().await, why, "trusted or not");
    for project in [MAIN, "shop"] {
        assert_eq!(names(project).await.len(), 5);
        assert_eq!(names(project).await[1].1, "Ready", "{project}: as it was");
    }

    // Each command as a shell reads it.
    let commands: Vec<&str> = why
        .split('`')
        .filter(|c| c.starts_with("pixelbots "))
        .collect();
    assert_eq!(commands.len(), 2, "{why}");
    for command in &commands {
        let words = std::process::Command::new("sh")
            .args(["-c", &command.replacen("pixelbots", "printf '%s\\n'", 1)])
            .output()
            .expect("sh");
        let words = String::from_utf8(words.stdout).expect("text");
        let words: Vec<&str> = words.lines().collect();
        let ["project", "change", project, "--columns", columns] = words[..] else {
            panic!("{words:?}");
        };
        let change = json!({ "name": project, "columns": columns });
        let _: ProjectInfo = call(&client, method::PROJECT_CHANGE, change).await;
    }
    assert!(why.ends_with("then delete the file"), "{why}");
    refused().await;
    std::fs::remove_file(&file).expect("deleted");
    reload(&client).await;
    let given = |id: &str, name: &str, acts_as| (id.to_string(), name.to_string(), acts_as);
    for project in [MAIN, "shop"] {
        assert_eq!(
            names(project).await,
            [
                given("found", "Found", CardColumn::Backlog),
                given("draft-it-now", "Draft it, now", CardColumn::Ready),
                given("ada-s-turn", "Ada's turn", CardColumn::InProgress),
                given("sent", "Sent", CardColumn::Review),
                given("closed", "Declined", CardColumn::Done),
            ],
            "{project}"
        );
    }
    // The card there is in the column that acts as it did.
    let there = card(&client, 1).await;
    assert_eq!(
        (there.column, there.place().column.id),
        (before.column, "sent".into())
    );
}

/// A yes is to the move as you were shown it: if the column is something
/// else by then, the card stays where it is and nothing starts, whatever
/// the bot's rules allow.
#[tokio::test(flavor = "multi_thread")]
async fn a_yes_to_a_move_whose_column_changed_meanwhile_moves_nothing() {
    let starts_work = line("Sent=ready").replace("Draft it=ready", "Draft it=backlog");
    let renamed = line("Mailed=review:sent");
    let gone = line("Mailed=review");
    let changed = "The columns of card #1's board changed while this waited";
    for (rules, now, told) in [
        (
            "move_card = \"ask\"\nready_card = \"ask\"",
            &starts_work,
            changed,
        ),
        (
            "move_card = \"ask\"\nready_card = \"always\"",
            &starts_work,
            changed,
        ),
        ("move_card = \"ask\"", &starts_work, "Nothing was written"),
        ("move_card = \"ask\"", &renamed, changed),
        (
            "move_card = \"ask\"",
            &gone,
            "There's no column `sent` on project `test-factory`'s board",
        ),
    ] {
        let turns = [moving(1, "sent"), done()];
        let (d, _dir) = start(turns, SENT, rules).await;
        let (client, mut notes) = d.watcher().await;
        let developers = json!({ "assignee": { "bot": "developer" } });
        yours(&client, "Ask Ada", developers).await;
        let run = post(&client, "all", "@lead send #1").await.runs[0].number;
        let ask = next_ask(&mut notes).await;
        change_columns(&client, now).await;
        resolve(&client, ask, GrantScope::Once, None)
            .await
            .expect("a yes");
        crate::move_cards::completed(&client, run).await;
        let results = last_results(&d);
        assert!(results[0].contains(told), "{rules}: {results:?}");
        assert!(results[0].contains("Nothing was written"), "{results:?}");
        assert_eq!(card(&client, 1).await.place().column.id, "found", "{rules}");
        assert_eq!(runs(&client).await.len(), 1, "{rules}: no work started");
    }
}

/// Whoever shows a board reads it again on `factory.loaded`, as a routine
/// may start for a card there: files put back to what they were before are
/// a new load too.
#[tokio::test(flavor = "multi_thread")]
async fn files_put_back_as_they_were_are_a_new_load() {
    let review = into("developer", "review");
    let with = |bot: &str| format!("[routine]\nname = \"sent\"\n\n{}", into(bot, "review"));
    let d = Daemon::start_with([], routines::with(MAC, &[("sent", &review)])).await;
    let client = d.client().await;
    let file = d.factory_path().join("routines/sent.toml");
    let loads = async || {
        let all = harness::events(&client).await;
        all.iter().filter(|e| e.kind == "factory.loaded").count()
    };
    // Say `text` is the routine now, edited outside Forge, and trust it:
    // whether it loads is another matter.
    let trusted = async |text: &str| {
        std::fs::write(&file, text).expect("write");
        // Refused while the files in force are ones that don't load.
        let _ = client
            .call::<_, Value>(method::FACTORY_RELOAD, json!({}))
            .await;
        let waiting = approvals(&client).await;
        let trust =
            |a: &&ApprovalInfo| matches!(&a.ask, Ask::Trust(t) if t.path == "routines/sent.toml");
        let ask = waiting.iter().find(trust).expect("the ask").id;
        resolve(&client, ask, GrantScope::Once, None)
            .await
            .expect("trusted");
    };
    let before = loads().await;
    trusted(&with("lead")).await;
    reload(&client).await;
    assert_eq!(loads().await, before + 1);
    trusted(&with("developer")).await;
    reload(&client).await;
    assert_eq!(loads().await, before + 2);
    reload(&client).await;
    assert_eq!(loads().await, before + 2, "nothing changed");

    // Put back after some that can't be loaded, with nothing in force.
    trusted(&with("lead")).await;
    reload(&client).await;
    trusted(&with("nobody")).await;
    client
        .call::<_, Value>(method::FACTORY_RELOAD, json!({}))
        .await
        .expect_err("there's no bot `nobody`");
    assert_eq!(loads().await, before + 3);
    trusted(&with("developer")).await;
    reload(&client).await;
    assert_eq!(loads().await, before + 4);
}

/// A card a bot makes is in the board's own backlog, called what it is.
#[tokio::test(flavor = "multi_thread")]
async fn a_card_a_bot_makes_goes_into_the_boards_own_backlog() {
    let args = json!({ "title": "Ask Cy" });
    let turns = [FakeTurn::call("", "create_card", &args), done()];
    let (d, _dir) = start(turns, SENT, "create_card = \"always\"").await;
    let (client, mut notes) = d.watcher().await;
    run_to_end(&client, &mut notes, "@lead note Cy", "completed").await;
    assert_eq!(
        last_results(&d),
        ["Made card #1 \"Ask Cy\" in Found of project `test-factory`'s board."]
    );
    assert_eq!(
        card(&client, 1).await.place().column,
        column("found", "Found", CardColumn::Backlog)
    );
}
