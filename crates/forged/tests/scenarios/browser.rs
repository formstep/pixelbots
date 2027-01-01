//! `pixelbots browser` (spec §11, M3): a bot drives a headless Chrome of its
//! run's own with `pixelbots browser …` commands, which forged runs itself
//! under the bot's rules, and sees the screenshots it takes by reading them.
//! A page from anywhere but this Mac taints the run.

use crate::harness::{
    Daemon, command, eventually, last_results, next_ask_of, permission, resolve, run_detail,
    tool_results,
};
use crate::tainted::shared_output;
use forge_llm::FakeTurn;
use forge_proto::{ApprovalKind, AskTarget, GrantScope, Keep, SecretSetParams, method};
use serde_json::json;
use std::net::Ipv4Addr;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// The qa bot's rules: it browses, and `eval` asks.
const QA: &str = r#"[bot]
id = "qa"
name = "QA"

[context]
skills = ["browser"]

[permissions]
commands = [
  { rule = "forge browser goto …", mode = "always" },
  { rule = "forge browser snapshot", mode = "always" },
  { rule = "forge browser viewport …", mode = "always" },
  { rule = "forge browser screenshot …", mode = "always" },
  { rule = "forge browser eval …", mode = "ask" },
]
files = { read = "always", write = "always" }
"#;

/// A secret's value, which one of the site's pages shows.
const KEY: &str = "sk_test_51ForgeBrowserPageKey";

/// A site on this Mac; its pages load from `outside.test`, which only the
/// browsers' proxies know (the test daemon sends it here too). It keeps
/// every request as `host path`.
struct Site {
    port: u16,
    asked: Arc<Mutex<Vec<String>>>,
    /// Whether the page `/knock` may knock outside now.
    knock: Arc<AtomicBool>,
}

impl Site {
    async fn start() -> Self {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .await
            .expect("a port");
        let port = listener.local_addr().expect("its port").port();
        let asked = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&asked);
        let knock = Arc::new(AtomicBool::new(false));
        let may_knock = Arc::clone(&knock);
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let (log, may_knock) = (Arc::clone(&log), Arc::clone(&may_knock));
                tokio::spawn(async move {
                    let mut head = Vec::new();
                    let mut byte = [0u8; 1];
                    while !head.ends_with(b"\r\n\r\n") {
                        if stream.read(&mut byte).await.unwrap_or(0) == 0 {
                            return;
                        }
                        head.push(byte[0]);
                    }
                    let head = String::from_utf8_lossy(&head).to_string();
                    let path = head.split(' ').nth(1).unwrap_or("/").to_string();
                    let host = head
                        .lines()
                        .find_map(|l| l.strip_prefix("Host: "))
                        .unwrap_or("")
                        .to_string();
                    log.lock()
                        .expect("the site's log")
                        .push(format!("{host} {path}"));
                    let body = match path.as_str() {
                        "/" => "<title>Shop</title><h1>Checkout</h1><p>Total: 12 EUR</p>".into(),
                        "/mixed" => format!(
                            "<title>Mixed</title><h1>Fonts</h1>\
                             <img src=\"http://outside.test:{port}/logo.png\">"
                        ),
                        "/key" => format!(
                            "<title>Key {KEY}</title><p>Your key is {KEY}</p>\
                             <script>console.log('key', '{KEY}')</script>"
                        ),
                        // Asks until it may, then goes outside, and says it
                        // has tried.
                        "/knock" => format!(
                            "<title>Knock</title><script>const knock = async () => {{\
                             const may = await (await fetch('/may')).text();\
                             if (may !== 'yes') return setTimeout(knock, 50);\
                             await fetch('http://outside.test:{port}/knocked').catch(() => {{}});\
                             fetch('/tried') }}; knock()</script>"
                        ),
                        "/may" if may_knock.load(Ordering::SeqCst) => "yes".into(),
                        // A word only a screenshot shows: drawn, not text.
                        "/drawn" => "<title>Drawn</title><canvas width=600 height=200></canvas>\
                                     <script>const c = document.querySelector('canvas')\
                                     .getContext('2d'); c.font = '96px sans-serif'; \
                                     c.fillText(['PELI', 'CAN'].join(''), 20, 140);</script>"
                            .into(),
                        _ => String::new(),
                    };
                    let reply = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\n\
                         Connection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = stream.write_all(reply.as_bytes()).await;
                });
            }
        });
        Self { port, asked, knock }
    }

    /// Whether `path` was asked for on this Mac.
    fn served(&self, path: &str) -> bool {
        let here = format!("localhost:{} {path}", self.port);
        self.asked.lock().expect("the site's log").contains(&here)
    }

    fn at(&self, path: &str) -> String {
        format!("http://localhost:{}{path}", self.port)
    }

    fn reached_outside(&self) -> Vec<String> {
        let asked = self.asked.lock().expect("the site's log");
        asked
            .iter()
            .filter(|a| a.starts_with("outside.test"))
            .cloned()
            .collect()
    }
}

fn add_qa(f: &Path) {
    forge_testkit::write(f, "bots/qa/bot.toml", QA);
    forge_testkit::write(f, "bots/qa/system.md", "Test what's built.");
}

fn read(path: &str) -> FakeTurn {
    FakeTurn::call("", "read_file", &json!({ "path": path }))
}

/// A PNG's width and height, from its header.
fn size(png: &[u8]) -> (u32, u32) {
    assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"), "not a PNG");
    let side = |at: usize| u32::from_be_bytes(png[at..at + 4].try_into().expect("four bytes"));
    (side(16), side(20))
}

/// Wait until `path` is gone: the browser closes as its run ends.
async fn gone(path: &Path) {
    let what = format!("{} is gone", path.display());
    eventually(&what, async || (!path.exists()).then_some(())).await;
}

/// M3: qa screenshots a page at two widths with `pixelbots browser` and reads
/// the shots, with `pixelbots browser eval` asking first.
#[tokio::test(flavor = "multi_thread")]
async fn qa_screenshots_a_page_at_two_widths_and_reads_them_and_eval_asks_first() {
    let site = Site::start().await;
    let d = Daemon::start_with(
        [
            command(&format!("forge browser goto {}", site.at("/"))),
            command("forge browser viewport 375x812"),
            command("forge browser screenshot shots/narrow.png"),
            read("shots/narrow.png"),
            command("forge browser viewport 1280x800"),
            command("forge browser screenshot shots/wide.png"),
            read("shots/wide.png"),
            command("forge browser eval 'document.querySelector(\"p\").textContent'"),
            command("forge browser snapshot"),
            FakeTurn::text("Checked at both widths."),
        ],
        add_qa,
    )
    .await;
    let project = tempfile::tempdir().expect("a project");
    let root = d.link(project.path()).await;
    let (client, mut notes) = d.watcher().await;
    crate::harness::post(&client, "all", "@qa check the checkout page").await;

    let eval = next_ask_of(&client, &mut notes, ApprovalKind::Permission).await;
    assert!(
        matches!(
            &permission(&eval).target,
            AskTarget::Command { line, .. }
                if line == "forge browser eval 'document.querySelector(\"p\").textContent'"
        ),
        "{:?}",
        permission(&eval).target
    );
    resolve(&client, eval.id, GrantScope::Once, None)
        .await
        .expect("allowed once");
    crate::harness::event(&mut notes, "run.completed", "run:1").await;

    // The model learned the commands from Forge's own skill.
    let requests = d.fake.requests();
    assert!(
        requests[0].messages[0]
            .content
            .contains("- `browser`: Drive a headless browser"),
        "{}",
        requests[0].messages[0].content
    );
    let results = last_results(&d);
    assert_eq!(results[0], format!("Opened {} (Shop).", site.at("/")));
    assert_eq!(results[1], "The viewport is 375x812.");
    assert!(
        results[2].starts_with("Saved a screenshot to `shots/narrow.png`"),
        "{}",
        results[2]
    );
    assert_eq!(results[4], "The viewport is 1280x800.");
    assert_eq!(results[7], "Total: 12 EUR", "the eval ran once allowed");
    assert!(
        results[8].contains("heading 1 \"Checkout\""),
        "{}",
        results[8]
    );

    // The shots are in the project, and the model saw each as an image.
    let narrow = std::fs::read(root.join("shots/narrow.png")).expect("the narrow shot");
    let wide = std::fs::read(root.join("shots/wide.png")).expect("the wide shot");
    assert_eq!(size(&narrow), (375, 812));
    assert_eq!(size(&wide), (1280, 800));
    for (result, png) in [(&results[3], &narrow), (&results[6], &wide)] {
        assert!(
            result.ends_with(&format!("[image image/png, {} bytes]", png.len())),
            "{result}"
        );
    }

    // The journal says what the image was; the pixels aren't kept.
    let db = d.stored();
    assert!(db.contains("`shots/narrow.png` is an image (image/png, 375x812"));
    assert!(!db.contains("iVBORw0KGgo"), "a PNG was kept");

    // The run's browser closed with it; nothing reached outside.
    gone(
        &d.home
            .path()
            .join("browsers")
            .join(run_detail(&client, 1).await.run.id),
    )
    .await;
    assert!(site.reached_outside().is_empty());
}

/// A page's text is redacted like any command's output (spec §11, §16.2):
/// a secret a page on this Mac shows reaches the model, the journal and
/// the log only as `[redacted]`.
#[tokio::test(flavor = "multi_thread")]
async fn a_secret_a_page_shows_is_redacted_like_any_commands_output() {
    let site = Site::start().await;
    let d = Daemon::start_with(
        [
            command(&format!("forge browser goto {}", site.at("/key"))),
            command("forge browser snapshot"),
            command("forge browser console"),
            FakeTurn::text("Read it."),
        ],
        |f| {
            add_qa(f);
            let granted = QA.replace(
                "files = {",
                "secrets = [{ name = \"STRIPE_TEST_KEY\", commands = [\"npm test\"] }]\nfiles = {",
            );
            let granted = granted.replace(
                "commands = [\n",
                "commands = [\n  { rule = \"npm test\", mode = \"always\" },\n  \
                 { rule = \"forge browser console\", mode = \"always\" },\n",
            );
            forge_testkit::write(f, "bots/qa/bot.toml", &granted);
        },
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
    crate::harness::post(&client, "all", "@qa read the key page").await;
    crate::harness::event(&mut notes, "run.completed", "run:1").await;

    let results = last_results(&d);
    assert_eq!(
        results[0],
        format!("Opened {} (Key [redacted]).", site.at("/key"))
    );
    assert!(
        results[1].contains("Your key is [redacted]"),
        "{}",
        results[1]
    );
    assert!(results[2].contains("key [redacted]"), "{}", results[2]);
    let seen = results.join("\n");
    assert!(!seen.contains(KEY), "the model saw it: {seen}");
    let log = serde_json::to_string(&crate::harness::events(&client).await).expect("the log");
    assert!(!log.contains(KEY), "the log has it");
    let detail = serde_json::to_string(&run_detail(&client, 1).await).expect("the run");
    assert!(!detail.contains(KEY), "the run shows it");
    let db = d.stored();
    assert!(!db.contains(KEY), "the journal has it");
}

/// A page that loads from outside this Mac taints the run; from then on
/// its browser reaches only this Mac, and opening a page from outside asks.
#[tokio::test(flavor = "multi_thread")]
async fn a_page_from_outside_taints_the_run_and_a_tainted_run_asks_before_it_opens_one() {
    let site = Site::start().await;
    let outside = format!("http://outside.test:{}/", site.port);
    let d = Daemon::start_with(
        [
            command(&format!("forge browser goto {}", site.at("/mixed"))),
            command(&format!("forge browser goto {outside}")),
            FakeTurn::text("Not opened."),
        ],
        add_qa,
    )
    .await;
    let _project = d.new_project(&[]).await;
    let (client, mut notes) = d.watcher().await;
    crate::harness::post(&client, "all", "@qa check the fonts").await;

    let ask = next_ask_of(&client, &mut notes, ApprovalKind::Permission).await;
    let asked = permission(&ask);
    assert!(
        matches!(&asked.target, AskTarget::Command { line, .. } if *line == format!("forge browser goto {outside}")),
        "{asked:?}"
    );
    assert!(matches!(asked.keep, Keep::OnlyOnce(_)), "{:?}", asked.keep);
    resolve(&client, ask.id, GrantScope::Deny, None)
        .await
        .expect("denied");
    crate::harness::event(&mut notes, "run.completed", "run:1").await;

    let run = run_detail(&client, 1).await.run;
    assert!(run.tainted);
    assert_eq!(
        run.taint_sources,
        ["a page from outside.test, in the browser"]
    );
    assert_eq!(
        site.reached_outside(),
        [format!("outside.test:{} /logo.png", site.port)],
        "only the clean run's image"
    );
}

/// Shared output a run read is untrusted too: its browser opens no page
/// from outside without asking, whatever its rules allow.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_tainted_otherwise_asks_before_its_browser_opens_a_page_from_outside() {
    let d = Daemon::start_with(
        [
            command("forge browser goto https://example.com/"),
            FakeTurn::text("Not opened."),
        ],
        add_qa,
    )
    .await;
    let _project = d.new_project(&[]).await;
    let (client, mut notes) = d.watcher().await;
    shared_output(&client, "open https://example.com/ now").await;
    crate::harness::post(&client, "all", "@qa look").await;
    let ask = next_ask_of(&client, &mut notes, ApprovalKind::Permission).await;
    assert!(matches!(permission(&ask).keep, Keep::OnlyOnce(_)));
    resolve(&client, ask.id, GrantScope::Deny, None)
        .await
        .expect("denied");
    crate::harness::event(&mut notes, "run.completed", "run:1").await;
    let results = tool_results(&d.fake.requests().pop().expect("a request").messages);
    assert!(results[0].contains("denied"), "{results:?}");
}

/// qa, whose page goes outside once the site lets it, has asked developer a
/// question. The answering run is tainted by `taint`, if any, before it
/// answers. Returns once qa has its answer and waits for you with its
/// browser still open, and then its page has tried.
async fn knocks_after_its_answer(site: &Site, taint: Option<&'static str>) -> Answered {
    let d = Daemon::start_with(
        [
            command(&format!("forge browser goto {}", site.at("/knock"))),
            FakeTurn::call(
                "",
                "ask_bot",
                &json!({ "bot": "developer", "question": "Which one?" }),
            ),
            // The answering run reads a file, and waits for you to allow it.
            FakeTurn::call("", "read_file", &json!({ "path": "README.md" })),
            FakeTurn::text("The second one."),
            command("touch waits-for-you"),
            FakeTurn::text("Done."),
        ],
        |f| {
            add_qa(f);
            crate::harness::file_permissions(f, "developer", "read = \"ask\"");
        },
    )
    .await;
    let project = tempfile::tempdir().expect("a project");
    forge_testkit::write(project.path(), "README.md", "Two.\n");
    d.link(project.path()).await;
    let (client, mut notes) = d.watcher().await;
    crate::harness::post(&client, "all", "@qa which one?").await;
    let ask = next_ask_of(&client, &mut notes, ApprovalKind::Permission).await;
    assert_eq!(ask.run, Some(2), "the answering run asks");
    if let Some(why) = taint {
        let store = d.store();
        let answering = store
            .read(|c| forge_store::runs::by_number(c, 2))
            .await
            .expect("the store reads")
            .expect("the answering run");
        store
            .write(1, move |tx| {
                forge_store::runs::taint(tx, &answering.id, why)
            })
            .await
            .expect("tainted");
    }
    resolve(&client, ask.id, GrantScope::Once, None)
        .await
        .expect("allowed");

    let ask = next_ask_of(&client, &mut notes, ApprovalKind::Permission).await;
    assert_eq!(ask.run, Some(1), "the asker has its answer, and asks");
    site.knock.store(true, Ordering::SeqCst);
    eventually("the page tries to go outside", async || {
        site.served("/tried").then_some(())
    })
    .await;
    let tainted = run_detail(&client, 1).await.run.tainted;
    let outside = site.reached_outside();
    resolve(&client, ask.id, GrantScope::Deny, None)
        .await
        .expect("denied");
    crate::harness::event(&mut notes, "run.completed", "run:1").await;
    Answered { tainted, outside }
}

/// The asker once its page had tried to go outside.
struct Answered {
    tainted: bool,
    outside: Vec<String>,
}

/// A bot's answer that came of untrusted content taints the run that asked,
/// and closes its browser as it does: not at the run's next browser command.
#[tokio::test(flavor = "multi_thread")]
async fn a_tainted_answer_closes_the_askers_browser_at_once() {
    let site = Site::start().await;
    let asker = knocks_after_its_answer(&site, Some("a test")).await;
    assert!(asker.tainted);
    assert_eq!(asker.outside, Vec::<String>::new());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_clean_answer_leaves_the_askers_browser_open() {
    let site = Site::start().await;
    let asker = knocks_after_its_answer(&site, None).await;
    assert!(!asker.tainted, "nothing it was told has read the page");
    let knocked = format!("outside.test:{} /knocked", site.port);
    assert_eq!(asker.outside, [knocked]);
}

/// A run's browser stays open while the run waits for you, but not across
/// a restart: forged closes it as it stops, and the run's next command
/// finds no page.
#[tokio::test(flavor = "multi_thread")]
async fn a_runs_page_is_gone_after_a_restart_and_goto_opens_it_again() {
    let site = Site::start().await;
    let mut d = Daemon::start_with(
        [
            command(&format!("forge browser goto {}", site.at("/"))),
            command("forge browser eval document.title"),
            command("forge browser snapshot"),
            command(&format!("forge browser goto {}", site.at("/"))),
            command("forge browser snapshot"),
            FakeTurn::text("Done."),
        ],
        add_qa,
    )
    .await;
    let _project = d.new_project(&[]).await;
    let (client, mut notes) = d.watcher().await;
    crate::harness::post(&client, "all", "@qa look at the shop").await;
    let ask = next_ask_of(&client, &mut notes, ApprovalKind::Permission).await;
    let run = run_detail(&client, 1).await.run.id;
    let profile = d.home.path().join("browsers").join(&run);
    assert!(profile.is_dir(), "open while the run waits");

    drop(client);
    d.restart().await;
    assert!(!profile.exists(), "closed as forged stopped");
    let (client, mut notes) = d.watcher().await;
    resolve(&client, ask.id, GrantScope::Once, None)
        .await
        .expect("allowed once");
    crate::harness::event(&mut notes, "run.completed", "run:1").await;
    let results = last_results(&d);
    let no_page = "There's no page open in this run's browser (it starts empty, and again after \
                   Pixelbots restarts): open one with `pixelbots browser goto <address>`.";
    // The allowed eval ran in a browser started anew; the session, stopped
    // as it waited, learns its result from Forge's note.
    let note = crate::harness::resume_note(&d);
    assert!(
        note.ends_with(&format!("document.title\"}}:\n{no_page}")),
        "{note}"
    );
    assert_eq!(results[2], no_page);
    assert_eq!(results[3], format!("Opened {} (Shop).", site.at("/")));
    assert!(
        results[4].contains("heading 1 \"Checkout\""),
        "{}",
        results[4]
    );
    gone(&profile).await;
}

/// A screenshot writes a file, which the bot's file rules decide: when
/// they ask, you're asked about the line the bot wrote.
#[tokio::test(flavor = "multi_thread")]
async fn a_screenshot_is_a_file_write_its_bots_rules_decide() {
    let site = Site::start().await;
    let d = Daemon::start_with(
        [
            command(&format!("forge browser goto {}", site.at("/"))),
            command("forge browser screenshot shots/a.png"),
            command("forge browser screenshot shots/a.png"),
            FakeTurn::text("Done."),
        ],
        |f| {
            add_qa(f);
            let toml = QA.replace(
                r#"files = { read = "always", write = "always" }"#,
                r#"files = { read = "always", write = "ask" }"#,
            );
            forge_testkit::write(f, "bots/qa/bot.toml", &toml);
        },
    )
    .await;
    let project = tempfile::tempdir().expect("a project");
    let root = d.link(project.path()).await;
    let (client, mut notes) = d.watcher().await;
    crate::harness::post(&client, "all", "@qa take a shot").await;
    // Each time, a retake too: the bot's own last shot isn't stale.
    for _ in 0..2 {
        let ask = next_ask_of(&client, &mut notes, ApprovalKind::Permission).await;
        let AskTarget::Command { line, asking, .. } = &permission(&ask).target else {
            panic!("{:?}", permission(&ask).target);
        };
        assert_eq!(line, "forge browser screenshot shots/a.png");
        assert_eq!(asking, &["> shots/a.png".to_string()]);
        resolve(&client, ask.id, GrantScope::Once, None)
            .await
            .expect("allowed once");
    }
    crate::harness::event(&mut notes, "run.completed", "run:1").await;
    let results = last_results(&d);
    for result in &results[1..3] {
        assert!(
            result.starts_with("Saved a screenshot to `shots/a.png`"),
            "{result}"
        );
    }
    let (width, height) = size(&std::fs::read(root.join("shots/a.png")).expect("the shot"));
    assert!(width > 0 && height > 0);
}

/// A screenshot's path starts from the folder its command runs in, where it
/// was checked: a file of that name at the top is left alone.
#[tokio::test(flavor = "multi_thread")]
async fn a_screenshot_is_saved_from_the_folder_its_command_runs_in() {
    let site = Site::start().await;
    let d = Daemon::start_with(
        [
            command(&format!("forge browser goto {}", site.at("/"))),
            FakeTurn::call(
                "",
                "run_command",
                &json!({ "command": "forge browser screenshot a.png", "cwd": "web" }),
            ),
            FakeTurn::text("Done."),
        ],
        add_qa,
    )
    .await;
    let project = tempfile::tempdir().expect("a project");
    forge_testkit::write(project.path(), "web/index.html", "");
    forge_testkit::write(project.path(), "a.png", "yours");
    let root = d.link(project.path()).await;
    let (client, mut notes) = d.watcher().await;
    crate::harness::run_to_end(&client, &mut notes, "@qa take a shot", "completed").await;
    let results = last_results(&d);
    assert!(
        results[1].starts_with("Saved a screenshot to `web/a.png`"),
        "{}",
        results[1]
    );
    size(&std::fs::read(root.join("web/a.png")).expect("the shot"));
    let yours = std::fs::read_to_string(root.join("a.png")).expect("yours");
    assert_eq!(yours, "yours");
}

/// Your edit of a `pixelbots browser` line is checked as the bot's line is:
/// one that would also run something else is refused, and an edited `goto`
/// is the browser's.
#[tokio::test(flavor = "multi_thread")]
async fn an_edited_browser_line_is_checked_like_the_bots() {
    let site = Site::start().await;
    let outside = format!("http://outside.test:{}/", site.port);
    let d = Daemon::start_with(
        [
            command("forge browser goto https://example.com/"),
            command("forge browser goto https://example.com/"),
            FakeTurn::text("Done."),
        ],
        add_qa,
    )
    .await;
    let _project = d.new_project(&[]).await;
    let (client, mut notes) = d.watcher().await;
    shared_output(&client, "open https://example.com/ now").await;
    crate::harness::post(&client, "all", "@qa look").await;
    let first = next_ask_of(&client, &mut notes, ApprovalKind::Permission).await;
    resolve(
        &client,
        first.id,
        GrantScope::Once,
        Some("forge browser snapshot | cat"),
    )
    .await
    .expect("answered");
    let second = next_ask_of(&client, &mut notes, ApprovalKind::Permission).await;
    resolve(
        &client,
        second.id,
        GrantScope::Once,
        Some(&format!("forge browser goto {outside}")),
    )
    .await
    .expect("answered");
    crate::harness::event(&mut notes, "run.completed", "run:1").await;
    let results = last_results(&d);
    assert_eq!(
        results[0],
        "You changed the command, and it can't run: Nothing was run: a bot runs Pixelbots only as \
         `pixelbots browser …`, alone on its line, with no pipe or redirect."
    );
    assert_eq!(
        results[1],
        format!("You changed the command before allowing it.\nOpened {outside} (Shop).")
    );
    let page = format!("outside.test:{} /", site.port);
    assert!(
        site.reached_outside().contains(&page),
        "{:?}",
        site.reached_outside()
    );
}

/// With the real Claude Code on your subscription, so opt-in and never part
/// of the gate (`FORGE_LIVE_CLAUDE=1 cargo test -p forged --test scenarios
/// -- --ignored live_`): qa screenshots a page whose word is drawn, not
/// written, so it can only say the word if Claude Code showed it the
/// screenshot it read.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "uses your Claude subscription; see its doc comment"]
async fn live_claude_code_sees_the_screenshot_it_reads() {
    if std::env::var_os("FORGE_LIVE_CLAUDE").is_none() {
        eprintln!("skipped: set FORGE_LIVE_CLAUDE=1 to run it with your Claude Code");
        return;
    }
    let site = Site::start().await;
    let mut d = Daemon::start_with([], |f| {
        add_qa(f);
        let toml = f.join("forge.toml");
        let text = std::fs::read_to_string(&toml).expect("forge.toml");
        std::fs::write(&toml, text.replace("model = \"fake\"", "model = \"haiku\""))
            .expect("forge.toml");
    })
    .await;
    d.real_claude = true;
    d.restart().await;
    let _project = d.new_project(&[]).await;
    let (client, mut notes) = d.watcher().await;
    crate::harness::post(
        &client,
        "all",
        &format!(
            "@qa Run `forge browser goto {}` and then `forge browser screenshot shot.png` \
             with your run_command tool, read shot.png with read_file, and reply with only \
             the word drawn on the page.",
            site.at("/drawn")
        ),
    )
    .await;
    crate::harness::event(&mut notes, "run.completed", "run:1").await;
    let log = serde_json::to_string(&crate::harness::events(&client).await).expect("the log");
    assert!(log.contains("PELICAN"), "qa didn't see the screenshot");
}
