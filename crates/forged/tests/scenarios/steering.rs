//! What bots do in a Chrome of yours through the Pixelbots extension (ADR 43): on the
//! sites you switched on they act without asking, on the ones you only
//! listed they read, and nothing else is opened. The test is the extension
//! here, as in `reader.rs`.

use crate::harness::{
    Daemon, bot_toml, call, command, event, eventually, last_results, next_ask_of, permission,
    post, refusal, resolve, run_detail,
};
use crate::reader::{Wire, connected};
use forge::ClientError;
use forge_llm::FakeTurn;
use forge_proto::{
    ApprovalKind, AskTarget, GrantScope, ReaderSentOn, ReaderStatus, ReaderStepped, code, method,
};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

/// The developer may do anything there but press a key.
const STEERS: &str = r#"[permissions]
commands = [
  { rule = "forge browser chrome …", mode = "always" },
  { rule = "forge browser chrome press …", mode = "never" },
]
"#;

/// `example.com` is switched on, `example.org` only listed.
fn sites() -> Value {
    json!({ "profile": "bots", "sites": ["example.com", "example.org"], "acts": ["example.com"] })
}

/// An extension that takes each step it's given, and says `text` of a
/// snapshot. A click on `@e4` leads to `example.org`, and one on `@e5` to an
/// app. Gives its log: every step with its tab and which sites it may lead
/// to, and the tabs it closed.
async fn extension(d: &Daemon, text: &str) -> Arc<Mutex<Vec<Value>>> {
    let log = Arc::new(Mutex::new(Vec::new()));
    let (given, text, mut wire) = (Arc::clone(&log), text.to_string(), Wire::start(d.socket()));
    std::thread::spawn(move || {
        let (mut done, mut at) = (Value::Null, Value::Null);
        loop {
            let mut next = sites();
            next["done"] = done;
            let Ok(answer) = wire.say(&next).and_then(|()| wire.hear()) else {
                return;
            };
            done = Value::Null;
            if let Some(closed) = answer.get("close") {
                let closed = json!({ "close": closed });
                given.lock().expect("its log").push(closed);
            }
            let (id, outcome) = if let Some(step) = answer.get("step") {
                let what = &step["what"];
                let logged = json!({ "tab": step["tab"], "reach": step["reach"], "what": what });
                given.lock().expect("its log").push(logged);
                let mut status = Value::Null;
                if let Some(url) = what["goto"].get("url") {
                    (at, status) = (url.clone(), json!(200));
                }
                match what["click"]["element"].as_u64() {
                    Some(4) => (at, status) = (json!("https://example.org/led"), json!(302)),
                    Some(5) => (at, status) = (json!("app:signed-in?code=1"), json!(302)),
                    _ => {}
                }
                let text = if what == "snapshot" {
                    &text
                } else {
                    "Clicked."
                };
                let page = json!({ "url": at, "title": "A page", "status": status, "text": text });
                (&step["id"], page)
            } else if let Some(page) = answer["page"].get("id") {
                // Every page read sends Chrome on.
                let away = "https://bank.test/account?token=1";
                let away = json!({ "url": away, "title": "", "status": 302, "text": "" });
                (page, away)
            } else {
                continue;
            };
            done = json!({ "id": id, "outcome": { "page": outcome } });
        }
    });
    connected(d).await;
    log
}

fn whats(log: &Mutex<Vec<Value>>) -> Vec<Value> {
    let log = log.lock().expect("its log");
    log.iter()
        .filter_map(|it| it.get("what").cloned())
        .collect()
}

/// Which sites each step might lead to.
fn reaches(log: &Mutex<Vec<Value>>) -> Vec<Value> {
    let log = log.lock().expect("its log");
    log.iter()
        .filter_map(|it| it.get("reach").cloned())
        .collect()
}

fn goto(url: &str) -> Value {
    json!({ "goto": { "url": url } })
}

/// Reading a page marks the run, and a marked run asks before it opens
/// anything outside: except where you switched acting on.
#[tokio::test(flavor = "multi_thread")]
async fn a_bot_acts_without_asking_where_you_switched_it_on_and_asks_elsewhere() {
    let d = Daemon::start_with(
        [
            command("forge browser chrome goto https://example.com/a"),
            command("forge browser chrome snapshot"),
            command("forge browser chrome click @e3"),
            command("forge browser chrome goto https://example.com/b"),
            command("forge browser chrome press Enter"),
            command("forge browser chrome goto https://bank.test/told"),
            command("forge browser chrome goto https://example.org/c"),
            command("forge browser chrome click @e3"),
            FakeTurn::text("Done."),
        ],
        |f| bot_toml(f, "developer", STEERS),
    )
    .await;
    let _project = d.new_project(&[]).await;
    let log = extension(&d, "button \"Send\" [@e3]").await;
    let (client, mut notes) = d.watcher().await;
    post(&client, "all", "@developer do it").await;

    for (line, answer) in [
        (
            "forge browser chrome goto https://bank.test/told",
            GrantScope::Once,
        ),
        (
            "forge browser chrome goto https://example.org/c",
            GrantScope::Once,
        ),
    ] {
        let ask = next_ask_of(&client, &mut notes, ApprovalKind::Permission).await;
        let target = &permission(&ask).target;
        assert!(
            matches!(target, AskTarget::Command { line: asked, .. } if asked == line),
            "{target:?}"
        );
        resolve(&client, ask.id, answer, None)
            .await
            .expect("answered");
    }
    event(&mut notes, "run.completed", "run:1").await;

    let click = json!({ "click": { "element": 3 } });
    assert_eq!(
        whats(&log),
        [
            goto("https://example.com/a"),
            json!("snapshot"),
            click,
            goto("https://example.com/b"),
            goto("https://example.org/c"),
        ]
    );
    // Your yes to the last one is what lets it lead to any site you listed;
    // so did having read nothing yet, for the first.
    assert_eq!(
        reaches(&log),
        [
            "listed",
            "switched_on",
            "switched_on",
            "switched_on",
            "listed"
        ]
    );
    let results = last_results(&d);
    let said = [
        (0, "Opened https://example.com/a (A page)."),
        (1, "button \"Send\" [@e3]"),
        (2, "Clicked."),
        (3, "Opened https://example.com/b (A page)."),
        // Your yes opens no site that isn't on your list.
        (
            5,
            "Not done: `bank.test` isn't a site the Pixelbots extension may read",
        ),
        (6, "Opened https://example.org/c (A page)."),
        (
            7,
            "Not done: bots may read `example.org` but not click or type there",
        ),
    ];
    for (at, said) in said {
        assert!(results[at].contains(said), "{said:?}: {}", results[at]);
    }
    assert!(!results[4].contains("Pressed"), "never: {}", results[4]);
    let run = run_detail(&client, 1).await.run;
    assert_eq!(
        run.taint_sources,
        [
            "a page from example.com, in the browser",
            "a page from example.org, in the browser"
        ]
    );
    // The tab was the run's, and goes with it.
    let tab = log.lock().expect("its log")[0]["tab"].clone();
    eventually("its tab is closed", async || {
        let last = log.lock().expect("its log").last().cloned();
        (last == Some(json!({ "close": [tab] }))).then_some(())
    })
    .await;
}

/// A page can't lead a run that has read it where the run would have to ask.
#[tokio::test(flavor = "multi_thread")]
async fn a_click_that_leads_where_a_bot_must_ask_first_says_so() {
    let d = Daemon::start_with(
        [
            command("forge browser chrome goto https://example.com/a"),
            command("forge browser chrome click @e4"),
            command("forge browser chrome goto https://example.com/b"),
            command("forge browser chrome click @e5"),
            FakeTurn::text("Done."),
        ],
        |f| bot_toml(f, "developer", STEERS),
    )
    .await;
    let _project = d.new_project(&[]).await;
    let _log = extension(&d, "words").await;
    let (client, mut notes) = d.watcher().await;
    post(&client, "all", "@developer do it").await;
    event(&mut notes, "run.completed", "run:1").await;
    let results = last_results(&d);
    let why = "Not done: that leads to `example.org`, where bots may read but not click or type; \
               open it with `pixelbots browser chrome goto`, which asks first.";
    assert!(results[1].contains(why), "{}", results[1]);
    // An address that's no page's may hold a sign-in: it isn't told.
    let why =
        "Not done: the page sent Chrome on to an address the Pixelbots extension doesn't open.";
    assert!(results[3].contains(why), "{}", results[3]);
    assert!(!d.stored().contains("signed-in"), "the journal has it");
}

/// A run you stop leaves its step, and its tab, at once.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_you_stop_in_the_middle_of_a_step_leaves_its_tab() {
    let first = "forge browser chrome goto https://example.com/a";
    let d = Daemon::start_with([command(first)], |f| bot_toml(f, "developer", STEERS)).await;
    let _project = d.new_project(&[]).await;
    let (client, mut notes) = d.watcher().await;
    let mut wire = Wire::start(d.socket());
    wire.say(&sites()).expect("it's there");
    connected(&d).await;
    post(&client, "all", "@developer do it").await;
    let (step, mut wire) = tokio::task::spawn_blocking(move || (wire.hear(), wire))
        .await
        .expect("it hears");
    let step = step.expect("a step")["step"].clone();
    let run = json!({ "run": 1 });
    let _: Value = call(&client, method::RUN_CANCEL, run).await;
    event(&mut notes, "run.cancelled", "run:1").await;
    let next = tokio::task::spawn_blocking(move || wire.ask(&sites()));
    assert_eq!(next.await.expect("it hears")["close"], json!([step["tab"]]));
}

/// Without a rule for it, a bot asks first, on a site you switched on too:
/// its own rules come before your switch.
#[tokio::test(flavor = "multi_thread")]
async fn a_bot_without_a_rule_for_it_asks_before_anything_is_done() {
    let first = "forge browser chrome goto https://example.com/a";
    let d = Daemon::start([command(first), FakeTurn::text("Then not.")]).await;
    let _project = d.new_project(&[]).await;
    let log = extension(&d, "words").await;
    let (client, mut notes) = d.watcher().await;
    post(&client, "all", "@developer do it").await;
    let ask = next_ask_of(&client, &mut notes, ApprovalKind::Permission).await;
    resolve(&client, ask.id, GrantScope::Deny, None)
        .await
        .expect("denied");
    event(&mut notes, "run.completed", "run:1").await;
    assert!(log.lock().expect("its log").is_empty());
    assert!(!run_detail(&client, 1).await.run.tainted);
}

/// Chrome may have opened the page of a step that a run didn't wait for to
/// the end, so the run is marked, and the tab closed, all the same.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_that_stops_waiting_for_a_step_is_marked_and_leaves_no_tab() {
    let first = "forge browser chrome goto https://example.com/a";
    let d = Daemon::start_with([command(first), FakeTurn::text("Too slow.")], |f| {
        bot_toml(
            f,
            "developer",
            &format!("{STEERS}\n[budgets]\ntool_timeout = \"1s\"\n"),
        );
    })
    .await;
    let _project = d.new_project(&[]).await;
    let (client, mut notes) = d.watcher().await;
    let mut wire = Wire::start(d.socket());
    wire.say(&sites()).expect("it's there");
    connected(&d).await;
    post(&client, "all", "@developer do it").await;
    let (step, mut wire) = tokio::task::spawn_blocking(move || (wire.hear(), wire))
        .await
        .expect("it hears");
    let step = step.expect("a step")["step"].clone();
    event(&mut notes, "run.completed", "run:1").await;
    let said = &last_results(&d)[0];
    assert!(said.contains("Chrome didn't finish within 1 s."), "{said}");
    let run = run_detail(&client, 1).await.run;
    assert_eq!(
        run.taint_sources,
        ["a page from example.com, in the browser"]
    );

    let mut late = sites();
    let page = json!({ "url": "https://example.com/a", "title": "", "status": 200, "text": "" });
    late["done"] = json!({ "id": step["id"], "outcome": { "page": page } });
    let next = tokio::task::spawn_blocking(move || wire.ask(&late));
    assert_eq!(next.await.expect("it hears")["close"], json!([step["tab"]]));
}

/// What `pixelbots chrome-extension steer` and `pixelbots chrome-extension read` do, for you and for a
/// factory's own server.
#[tokio::test(flavor = "multi_thread")]
async fn you_act_where_you_switched_it_on_and_nowhere_else() {
    let d = Daemon::start([]).await;
    let client = d.client().await;
    let log = extension(&d, "words").await;
    let status: ReaderStatus = call(&client, method::READER_STATUS, Value::Null).await;
    assert_eq!(status.acts, ["example.com"]);
    let step = |tab: &str, line: &str| {
        let words: Vec<_> = line.split(' ').collect();
        json!({ "tab": tab, "words": words })
    };
    let take = async |tab: &str, line: &str| -> ReaderStepped {
        call(&client, method::READER_STEP, step(tab, line)).await
    };
    assert_eq!(
        take("1", "goto https://example.org/a").await.text,
        "Opened https://example.org/a (A page)."
    );
    let endless = "x".repeat(101);
    for (tab, line, why) in [
        ("1", "click @e3", "not click or type there"),
        ("2", "snapshot", "there's no page open in Chrome"),
        ("1", "goto https://bank.test/", "`bank.test` isn't a site"),
        ("1", "goto http://example.com/", "isn't an `https` address"),
        ("1", "eval document.cookie", "isn't a command"),
        ("", "snapshot", "a tab's name has 1 to 100 bytes"),
        (&endless, "snapshot", "a tab's name has 1 to 100 bytes"),
    ] {
        let (code, said) = refusal(&client, method::READER_STEP, step(tab, line)).await;
        assert!(
            [code::CONFLICT, code::INVALID_PARAMS].contains(&code),
            "{code}"
        );
        assert!(said.contains(why), "{line}: {said}");
    }
    assert_eq!(take("1", "snapshot").await.text, "words");
    assert_eq!(take("1", "close").await.url, None);
    assert_eq!(
        whats(&log),
        [goto("https://example.org/a"), json!("snapshot")]
    );

    for settle in [0, 21] {
        let params = json!({ "url": "https://example.com/", "settle": settle });
        let (code, said) = refusal(&client, method::READER_READ, params).await;
        assert_eq!(
            (code, said.as_str()),
            (code::INVALID_PARAMS, "a page settles for 1 to 20 seconds")
        );
    }
    // You're told in whole where a page sent Chrome; a bot, the site only.
    let params = json!({ "url": "https://example.com/", "settle": 20 });
    let sent = client.call::<_, Value>(method::READER_READ, params).await;
    let Err(ClientError::Rpc(e)) = sent else {
        panic!("{sent:?}");
    };
    assert!(!e.message.contains("token"), "{}", e.message);
    let to: ReaderSentOn = serde_json::from_value(e.data.expect("where to")).expect("an address");
    assert_eq!(to.sent_on, "https://bank.test/account?token=1");
}
