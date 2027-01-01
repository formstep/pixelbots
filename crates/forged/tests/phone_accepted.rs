//! R3's "usable when" (docs/spec-relay.md §12), with the programs you'd run
//! yourself: a throwaway `forged` with the fake `claude`, `forge` on the
//! Mac, `forge-fake-phone` for the iPhone, and a relay on this Mac between
//! them.
//!
//! Every key, pass and folder is made for the test. Only `forged` is this
//! crate's, so the others have to be built already: `cargo test --workspace`
//! does that.

use forge::Client;
use forge_phone::relay::{Hex, Pass};
use forge_proto::{PathParams, PostParams, PostResult, RunDetail, RunParams, RunStatus, method};
use forge_testkit::relay::Relay;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::{Child, ChildStderr, Command};
use tokio::time::{sleep, timeout};

const PASS: Pass = Pass(Hex([0xa1; 32]));
/// For what comes at once: a test that waits longer hangs.
const WAIT: Duration = Duration::from_secs(20);

/// A Mac with a Forge of its own, and a phone, in a folder that goes with
/// them.
struct Studio {
    relay: Relay,
    home: tempfile::TempDir,
    _forged: Child,
}

impl Studio {
    async fn open() -> Self {
        let home = tempfile::tempdir().expect("a folder");
        let relay = Relay::start(&[PASS]).await;
        let forged = Self::program(home.path(), Path::new(env!("CARGO_BIN_EXE_forged")))
            .env("FORGE_CLAUDE", env!("CARGO_BIN_EXE_forge-fake-claude"))
            .env("FORGE_LOG", "warn")
            .stdout(Stdio::null())
            .spawn()
            .expect("forged starts");
        let studio = Self {
            relay,
            home,
            _forged: forged,
        };
        let up = async {
            while Client::connect(&studio.socket()).await.is_err() {
                sleep(Duration::from_millis(20)).await;
            }
        };
        timeout(WAIT, up).await.expect("forged comes up");
        studio
    }

    /// `program` with nothing of yours: not your Forge, nor your home.
    fn program(home: &Path, program: &Path) -> Command {
        let mut command = Command::new(program);
        command
            .env("HOME", home)
            .env("FORGE_HOME", home)
            .env("FORGE_NO_LAUNCHD", "1")
            .stdin(Stdio::null())
            .kill_on_drop(true);
        command
    }

    fn socket(&self) -> PathBuf {
        self.home.path().join("forged.sock")
    }

    /// Another crate's program, with these words.
    fn run(&self, name: &str, words: &[&str]) -> Command {
        let built = Path::new(env!("CARGO_BIN_EXE_forged")).with_file_name(name);
        let how = "build it first: cargo build --workspace --bins";
        assert!(built.exists(), "there's no {}; {how}", built.display());
        let mut command = Self::program(self.home.path(), &built);
        command.args(words);
        command.stdout(Stdio::piped()).stderr(Stdio::piped());
        command
    }

    async fn output(&self, name: &str, words: &[&str]) -> Output {
        let done = timeout(WAIT, self.run(name, words).output()).await;
        done.expect("it ends").expect("it starts")
    }

    /// What `forge` prints.
    async fn forge(&self, words: &[&str]) -> String {
        let done = self.output("forge", words).await;
        assert!(done.status.success(), "{}", text(done.stderr));
        text(done.stdout)
    }

    /// What the Mac answers the phone, or why there's no answer.
    async fn phone_calls(&self, method: &str, params: &Value) -> Result<Value, String> {
        let params = params.to_string();
        let words = ["call", method, &params];
        let done = self.output("forge-fake-phone", &words).await;
        if done.status.success() {
            Ok(serde_json::from_slice(&done.stdout).expect("it's JSON"))
        } else {
            Err(text(done.stderr))
        }
    }

    /// `pixelbots phone pair` on the Mac and the phone that has its code: what
    /// both say once you compared the digits and pressed `y`.
    async fn pairs(&self) -> (String, String) {
        let relay = self.relay.named().to_string();
        let mut mac = self
            .run("forge", &["phone", "pair", "--relay", &relay])
            .stdin(Stdio::piped())
            .spawn()
            .expect("forge starts");
        let mut typed = mac.stdin.take().expect("its input");
        let pass = format!("{}\n", PASS.0);
        typed.write_all(pass.as_bytes()).await.expect("typed");
        let mut asks = mac.stderr.take().expect("what it asks");
        let code = first_line(&mut mac).await.expect("a code");

        let (mut phone, shows) = timeout(WAIT, self.phone_asks(&code))
            .await
            .expect("it asks");
        let digits = shows
            .strip_prefix("This phone shows ")
            .and_then(|rest| rest.strip_suffix(". Confirm it on the Mac."))
            .expect(&shows);
        let question = until(&mut asks, "[y/N] ").await;
        let same = format!("Fake phone asks to be paired. Does it show {digits}? [y/N] ");
        assert!(question.ends_with(&same), "{shows}\n{question}");
        assert!(phone.try_wait().expect("asked").is_none(), "it's in before");

        typed.write_all(b"y\n").await.expect("typed");
        let done = timeout(WAIT, phone.wait_with_output()).await;
        let done = done.expect("it's answered").expect("it ran");
        assert!(done.status.success(), "{}", text(done.stderr));
        let said = until(&mut asks, "phone 1.\n").await;
        let ended = timeout(WAIT, mac.wait()).await.expect("it ends");
        assert!(ended.expect("it ran").success());
        (said, text(done.stdout))
    }

    /// A phone that asks with `code`, and the line it shows. The code is
    /// there a moment before the relay has heard of its door.
    async fn phone_asks(&self, code: &str) -> (Child, String) {
        loop {
            let mut phone = self.run("forge-fake-phone", &["pair", code]);
            let mut phone = phone.spawn().expect("the phone starts");
            if let Some(shows) = first_line(&mut phone).await {
                return (phone, shows);
            }
        }
    }
}

fn text(bytes: Vec<u8>) -> String {
    String::from_utf8(bytes).expect("text")
}

/// The first line a program prints; the rest stays to be read. `None`: it
/// ended without one.
async fn first_line(program: &mut Child) -> Option<String> {
    let output = program.stdout.as_mut().expect("its output");
    let mut line = Vec::new();
    let read = async {
        // A byte at a time: a buffer would keep what comes after.
        while let Ok(byte) = output.read_u8().await {
            if byte == b'\n' {
                return Some(text(std::mem::take(&mut line)));
            }
            line.push(byte);
        }
        None
    };
    timeout(WAIT, read).await.expect("a line or its end")
}

/// What it says up to and with `end`.
async fn until(says: &mut ChildStderr, end: &str) -> String {
    let mut said = Vec::new();
    let read = async {
        while !said.ends_with(end.as_bytes()) {
            let byte = says.read_u8().await;
            let so_far = String::from_utf8_lossy(&said);
            said.push(byte.unwrap_or_else(|_| panic!("it never says {end:?}: {so_far}")));
        }
    };
    timeout(WAIT, read).await.expect("it says so");
    text(said)
}

/// Register a made-up factory and have a bot answer you there.
async fn a_chat(mac: &Client) -> tempfile::TempDir {
    let factory = forge_testkit::temp_factory();
    let path = factory.path().display().to_string();
    let _: Value = mac
        .call(method::FACTORY_REGISTER, PathParams { path })
        .await
        .expect("it's registered");
    let post = PostParams {
        factory: None,
        channel: "all".into(),
        text: "@developer hi".into(),
    };
    let posted: PostResult = mac.call(method::CHANNEL_POST, post).await.expect("posted");
    let run = posted.runs[0].number;
    let answered = async {
        loop {
            let params = RunParams { factory: None, run };
            let run: RunDetail = mac.call(method::RUN_GET, params).await.expect("the run");
            if run.run.status == RunStatus::Completed {
                return;
            }
            sleep(Duration::from_millis(20)).await;
        }
    };
    timeout(WAIT, answered).await.expect("the bot answers");
    factory
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_is_paired_reads_a_chat_and_is_cut_off_by_its_removal() {
    let studio = Studio::open().await;
    let mac = Client::connect(&studio.socket()).await.expect("it's up");
    let _factory = a_chat(&mac).await;
    let all = json!({ "channel": "all", "limit": 10 });
    let on_the_mac: Value = mac.call(method::CHANNEL_HISTORY, &all).await.expect("read");

    let (mac_says, phone_says) = studio.pairs().await;
    assert!(mac_says.ends_with("Paired as phone 1.\n"), "{mac_says}");
    assert_eq!(phone_says, "Paired as phone 1.\n");
    let listed = studio.forge(&["phone", "list"]).await;
    assert!(listed.contains("· connected\n"), "{listed}");
    assert!(
        listed.contains("  1  Fake phone   paired today "),
        "{listed}"
    );
    let key = studio.home.path().join("secrets/phone/mac-key");
    assert!(key.exists(), "the Mac has a key for its phones");

    // It reads what the Mac does, and writes nothing.
    let read = studio.phone_calls("channel.history", &all).await;
    assert_eq!(read.as_ref(), Ok(&on_the_mac));
    let authors: Vec<_> = on_the_mac.as_array().expect("messages").iter().collect();
    let authors: Vec<_> = authors.iter().map(|said| &said["author"]).collect();
    assert_eq!(authors, ["you", "developer"]);
    let post = json!({ "channel": "all", "text": "from the phone" });
    let refused = studio.phone_calls("channel.post", &post).await;
    let why = refused.expect_err("a phone only reads");
    assert!(why.contains("the Mac refused"), "{why}");
    let after: Value = mac.call(method::CHANNEL_HISTORY, &all).await.expect("read");
    assert_eq!(after, on_the_mac);

    // The removal cuts it off in the middle of what it follows.
    let from_the_start = json!({ "since_seq": 0, "deltas": false }).to_string();
    let mut listens = studio.run("forge-fake-phone", &["listen", &from_the_start]);
    let mut listens = listens.spawn().expect("the phone starts");
    let event = first_line(&mut listens).await.expect("an event");
    assert!(event.contains("\"method\":\"event\""), "{event}");
    let removed = studio.forge(&["phone", "remove", "1"]).await;
    assert_eq!(removed, "Removed phone 1 (Fake phone).\n");
    let cut = timeout(WAIT, listens.wait_with_output()).await;
    let cut = cut.expect("it's cut off").expect("it ran");
    assert!(!cut.status.success(), "{}", text(cut.stderr));

    let read = studio.phone_calls("channel.history", &all).await;
    read.expect_err("it isn't let in any more");
    let listed = studio.forge(&["phone", "list"]).await;
    assert!(listed.contains("No phone is paired."), "{listed}");
    assert!(!key.exists(), "the last phone's keys go");
}
