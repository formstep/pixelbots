//! The Pixelbots extension (ADR 37): a bot has pages read in a Chrome of yours with
//! `forge browser read`, on the sites you let its extension open, under the
//! bot's rules. Here the test is the extension: it talks to `forged reader`
//! as Chrome does, and `scripts/try_reader.py` tries the real one.

use crate::harness::{
    Daemon, bot_toml, call, command, event, eventually, last_results, next_ask_of, permission,
    post, refusal, resolve, run_detail,
};
use forge_llm::FakeTurn;
use forge_proto::{
    ApprovalKind, AskTarget, GrantScope, ReaderPage, ReaderStatus, SecretSetParams, code, method,
};
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::path::Path;
use std::sync::{Arc, Mutex};

const KEY: &str = "sk_test_51ForgeReaderPageKey";

/// The developer's rules: it may read, and is given a secret.
const READS: &str = r#"[permissions]
commands = [
  { rule = "forge browser read …", mode = "always" },
  { rule = "npm test", mode = "always" },
]
secrets = [{ name = "STRIPE_TEST_KEY", commands = ["npm test"] }]
"#;

/// How long the developer's tools may take, after its rules.
const ONE_SECOND: &str = "\n[budgets]\ntool_timeout = \"1s\"\n";

/// The extension's end of `forged reader`'s stdin and stdout.
pub struct Wire {
    to: std::io::PipeWriter,
    from: std::io::PipeReader,
}

impl Wire {
    /// Start what Chrome starts for the extension, joined to `socket`.
    pub fn start(socket: &Path) -> Self {
        let (hears, to) = std::io::pipe().expect("a pipe");
        let (from, says) = std::io::pipe().expect("a pipe");
        let socket = socket.to_path_buf();
        // It ends when either side goes, and says why on the wire.
        std::thread::spawn(move || forged::reader::host::serve(&socket, hears, says));
        Self { to, from }
    }

    pub fn say(&mut self, message: &Value) -> std::io::Result<()> {
        let message = message.to_string();
        let length = u32::try_from(message.len()).expect("a short message");
        self.to.write_all(&length.to_ne_bytes())?;
        self.to.write_all(message.as_bytes())
    }

    pub fn hear(&mut self) -> std::io::Result<Value> {
        heard(&mut self.from)
    }

    /// Say `message`, and what's answered.
    pub fn ask(&mut self, message: &Value) -> Value {
        self.say(message).expect("it's there");
        self.hear().expect("an answer")
    }
}

/// The next message on `from`.
fn heard(from: &mut std::io::PipeReader) -> std::io::Result<Value> {
    let mut length = [0; 4];
    from.read_exact(&mut length)?;
    let mut message = vec![0; u32::from_ne_bytes(length) as usize];
    from.read_exact(&mut message)?;
    Ok(serde_json::from_slice(&message).expect("JSON"))
}

/// What an extension that may read two sites asks first.
fn two_sites() -> Value {
    json!({ "profile": "bots", "sites": ["example.com", "example.org"] })
}

/// An extension that may read example.com and example.org: every page there
/// says `text`. Gives what it opened.
async fn extension(d: &Daemon, text: &str) -> Arc<Mutex<Vec<String>>> {
    let opened = Arc::new(Mutex::new(Vec::new()));
    let (log, text, mut wire) = (
        Arc::clone(&opened),
        text.to_string(),
        Wire::start(d.socket()),
    );
    std::thread::spawn(move || {
        let mut done = Value::Null;
        loop {
            let mut next = two_sites();
            next["done"] = done;
            let Ok(answer) = wire.say(&next).and_then(|()| wire.hear()) else {
                return;
            };
            done = Value::Null;
            if let Some(url) = answer["page"]["url"].as_str() {
                log.lock().expect("its log").push(url.to_string());
                let page = json!({ "url": url, "title": "A thread", "status": 200, "text": text });
                done = json!({ "id": answer["page"]["id"], "outcome": { "page": page } });
            }
        }
    });
    connected(d).await;
    opened
}

pub async fn connected(d: &Daemon) {
    let client = d.client().await;
    eventually("the extension is there", async || {
        let status: ReaderStatus = call(&client, method::READER_STATUS, Value::Null).await;
        status.connected.then_some(())
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bot_reads_the_pages_it_names_at_once_and_asks_before_it_reads_more() {
    let first = "forge browser read https://example.com/a https://bank.test/ https://example.org/b";
    let d = Daemon::start_with(
        [
            command(first),
            command("forge browser read https://example.com/c"),
            FakeTurn::text("Read them."),
        ],
        |f| bot_toml(f, "developer", READS),
    )
    .await;
    let _project = d.new_project(&[]).await;
    let (client, mut notes) = d.watcher().await;
    let set = SecretSetParams {
        factory: None,
        name: "STRIPE_TEST_KEY".into(),
        value: KEY.into(),
    };
    let () = client.call(method::SECRET_SET, set).await.expect("set");
    let opened = extension(&d, &format!("Use {KEY}.\u{200B}{}", "x".repeat(200_000))).await;

    post(&client, "all", "@developer what do they say?").await;
    // It has read pages from outside: whatever its rules say, it asks.
    let more = next_ask_of(&client, &mut notes, ApprovalKind::Permission).await;
    assert!(
        matches!(&permission(&more).target, AskTarget::Command { line, .. }
            if line == "forge browser read https://example.com/c"),
        "{:?}",
        permission(&more).target
    );
    resolve(&client, more.id, GrantScope::Deny, None)
        .await
        .expect("denied");
    event(&mut notes, "run.completed", "run:1").await;

    let opened = opened.lock().expect("its log").clone();
    assert_eq!(opened, ["https://example.com/a", "https://example.org/b"]);
    let results = last_results(&d);
    let said = &results[0];
    for part in [
        "Page: https://example.com/a\nTitle: A thread\n\nUse [redacted].\\u{200B}xxx",
        "https://bank.test/ wasn't read: `bank.test` isn't a site the Pixelbots extension may read",
        "Page: https://example.org/b\n",
        "… (cut: the rest is over 33333 characters)",
    ] {
        assert!(said.contains(part), "{part:?} isn't in {said:.900}");
    }
    assert!(said.chars().count() < 101_000, "{}", said.chars().count());
    assert!(!d.stored().contains(KEY), "the journal has the secret");
    let run = run_detail(&client, 1).await.run;
    assert_eq!(
        run.taint_sources,
        [
            "a page from example.com, in the browser",
            "a page from example.org, in the browser"
        ],
        "each page it opened, and no other"
    );
}

/// Without a rule for it, a bot asks first; denied, nothing is opened.
#[tokio::test(flavor = "multi_thread")]
async fn a_bot_without_a_rule_for_it_asks_before_anything_is_opened() {
    let read = "forge browser read https://example.com/a";
    let d = Daemon::start([command(read), FakeTurn::text("Then not.")]).await;
    let _project = d.new_project(&[]).await;
    let opened = extension(&d, "words").await;
    let (client, mut notes) = d.watcher().await;
    post(&client, "all", "@developer read it").await;
    let ask = next_ask_of(&client, &mut notes, ApprovalKind::Permission).await;
    resolve(&client, ask.id, GrantScope::Deny, None)
        .await
        .expect("denied");
    event(&mut notes, "run.completed", "run:1").await;
    assert!(opened.lock().expect("its log").is_empty());
    assert!(!run_detail(&client, 1).await.run.tainted);
}

/// Chrome may have opened the page of a run that didn't wait for it to the
/// end, so the run is marked all the same.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_that_stops_waiting_for_a_page_is_marked() {
    let read = "forge browser read https://example.com/a https://example.org/b";
    let d = Daemon::start_with([command(read), FakeTurn::text("Too slow.")], |f| {
        bot_toml(f, "developer", &format!("{READS}{ONE_SECOND}"));
    })
    .await;
    let _project = d.new_project(&[]).await;
    let (client, mut notes) = d.watcher().await;
    // It takes a page and says nothing more.
    let mut wire = Wire::start(d.socket());
    wire.say(&two_sites()).expect("it's there");
    connected(&d).await;
    post(&client, "all", "@developer read them").await;
    event(&mut notes, "run.completed", "run:1").await;
    let said = &last_results(&d)[0];
    assert!(
        said.ends_with("The rest weren't read: the pages took longer than 1 s."),
        "{said}"
    );
    let run = run_detail(&client, 1).await.run;
    assert_eq!(
        run.taint_sources,
        ["a page from example.com, in the browser"]
    );
}

/// One whose page never got its turn opened nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_that_only_waited_in_line_isnt_marked() {
    let read = "forge browser read https://example.org/b";
    let d = Daemon::start_with([command(read), FakeTurn::text("Too slow.")], |f| {
        bot_toml(f, "developer", &format!("{READS}{ONE_SECOND}"));
    })
    .await;
    let _project = d.new_project(&[]).await;
    let (client, mut notes) = d.watcher().await;
    // Chrome has a page of yours, and says nothing more.
    let mut wire = Wire::start(d.socket());
    wire.say(&two_sites()).expect("it's there");
    connected(&d).await;
    let yours = d.client().await;
    let yours = tokio::spawn(async move {
        let url = json!({ "url": "https://example.com/a" });
        refusal(&yours, method::READER_READ, url).await
    });
    let given = tokio::task::spawn_blocking(move || (wire.hear(), wire));
    let (given, _wire) = given.await.expect("it hears");
    let given = given.expect("a page")["page"]["url"].clone();
    assert_eq!(given, "https://example.com/a");

    post(&client, "all", "@developer read it").await;
    event(&mut notes, "run.completed", "run:1").await;
    let said = &last_results(&d)[0];
    assert!(said.starts_with("The rest weren't read"), "{said}");
    assert!(!run_detail(&client, 1).await.run.tainted, "it opened none");
    yours.abort();
}

/// What `pixelbots chrome-extension read` does, for you and for a factory's own server.
#[tokio::test(flavor = "multi_thread")]
async fn you_read_a_page_of_your_sites_and_no_other() {
    let d = Daemon::start([]).await;
    let client = d.client().await;
    let refused = async |url: &str| {
        let (code, why) = refusal(&client, method::READER_READ, json!({ "url": url })).await;
        assert!(
            [code::CONFLICT, code::INVALID_PARAMS].contains(&code),
            "{code}"
        );
        why
    };
    let away = refused("https://example.com/").await;
    assert!(
        away.starts_with("the Pixelbots extension isn't connected"),
        "{away}"
    );

    let opened = extension(&d, "words").await;
    let page: ReaderPage = call(
        &client,
        method::READER_READ,
        json!({ "url": "https://www.example.com/a" }),
    )
    .await;
    assert_eq!(
        (page.title.as_str(), page.text.as_str()),
        ("A thread", "words")
    );
    for (url, why) in [
        ("https://bank.test/", "`bank.test` isn't a site"),
        ("http://example.com/", "isn't an `https` address"),
        ("https://me@example.com/", "has a name or password"),
        ("chrome://settings", "isn't a web address"),
    ] {
        let said = refused(url).await;
        assert!(said.contains(why), "{url}: {said}");
    }
    assert_eq!(
        *opened.lock().expect("its log"),
        ["https://www.example.com/a"]
    );
}

/// `forged reader` passes on one request, so what the extension sends can't
/// reach the rest of forged; whatever is wrong is said to it, and that's the
/// end of the connection.
#[tokio::test(flavor = "multi_thread")]
async fn the_extension_can_ask_for_its_next_page_and_nothing_else() {
    let d = Daemon::start([]).await;
    let _opened = extension(&d, "words").await;
    let ask = |message: Value| {
        let mut wire = Wire::start(d.socket());
        let said = wire.ask(&message)["error"].as_str().map(String::from);
        wire.hear().expect_err("it has ended");
        said.unwrap_or_default()
    };
    for message in [
        json!({ "method": "daemon.restart" }),
        json!({ "jsonrpc": "2.0", "id": 1, "method": "run.list", "params": {} }),
        json!({ "profile": "bots", "sites": [], "method": "run.list" }),
        json!([]),
    ] {
        let said = ask(message);
        assert!(
            said.starts_with("the Pixelbots extension is another version"),
            "{said}"
        );
    }
    let Wire { mut to, mut from } = Wire::start(d.socket());
    let length = 4 * 1024 * 1024 + 1_u32;
    to.write_all(&length.to_ne_bytes()).expect("a length");
    drop(to);
    let said = heard(&mut from).expect("it says why");
    assert_eq!(said["error"], "the page is too long to pass on");
    let other = ask(json!({ "profile": "mine", "sites": ["bank.test"] }));
    assert!(
        other.starts_with("another Chrome profile is the reader"),
        "{other}"
    );

    let mut nowhere = Wire::start(Path::new("/nowhere/forged.sock"));
    let said = nowhere.hear().expect("it says why");
    assert_eq!(
        said["error"]
            .as_str()
            .map(|e| e.starts_with("Pixelbots isn't running")),
        Some(true),
        "{said}"
    );
}
