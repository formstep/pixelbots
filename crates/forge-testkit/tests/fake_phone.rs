//! A fake phone and a Mac's end exchange lines through
//! `forge_testkit::relay`, as a library and as `forge-fake-phone`.

use forge_phone::keys::{MacKey, PublicKey};
use forge_phone::link::LinkError;
use forge_phone::pairing::{PairingSecret, digits};
use forge_phone::relay::{Hex, Pass, PlaceKey};
use forge_phone::{Error, Peer};
use forge_testkit::fake_mac::{FakeMac, Seen};
use forge_testkit::fake_phone::{Asking, Connected, FakePhone, PhoneError};
use forge_testkit::relay::Relay;
use serde_json::{Value, json};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Output;
use std::time::Duration;
use tokio::process::Command;

const PASS: Pass = Pass(Hex([0xa5; 32]));
const DOOR: Hex<16> = Hex([9; 16]);

/// A Mac whose pairing door is open.
async fn mac(relay: &Relay, secret: PairingSecret) -> FakeMac {
    let key = MacKey::generate().expect("a key");
    let mac = FakeMac::open(&relay.named(), &PASS, &PlaceKey(Hex([7; 32])), key).await;
    let mut mac = mac.expect("the relay takes it");
    mac.doors(&[(secret.door(), Peer::Pairing)]).await;
    mac
}

/// The next request, which must be of this method.
async fn request(mac: &mut FakeMac, method: &str) -> (u32, Value) {
    let (ch, line) = mac.next_line().await;
    let request: Value = serde_json::from_str(&line).expect("JSON");
    assert_eq!(request["method"], method, "{request}");
    (ch, request)
}

fn answer(mac: &mut FakeMac, ch: u32, request: &Value, result: &Value) {
    let line = json!({ "jsonrpc": "2.0", "id": request["id"], "result": result });
    mac.send(ch, &line.to_string());
}

/// Let in the phone that asks. Gives the digits the Mac works out.
async fn confirm(mac: &mut FakeMac, secret: PairingSecret) -> String {
    let (ch, hello) = request(mac, "session.hello").await;
    let pair = &hello["params"]["pair"];
    assert_eq!(pair["secret"], secret.to_hex().to_string());
    let answers = {
        use base64::Engine;
        let der = pair["answer_key"].as_str().expect("its answer key");
        let der = base64::engine::general_purpose::STANDARD.decode(der);
        PublicKey::from_der(&der.expect("base64")).expect("a key")
    };
    let phone = mac.phone(ch).peer().expect("the key that asks");
    let shown = digits(&mac.key(), &phone, Some(&answers), &secret);
    // Both, until the answer is there: a phone's socket goes with its door.
    let doors = [(secret.door(), Peer::Pairing), (DOOR, Peer::Paired(phone))];
    mac.doors(&doors).await;
    let paired = json!({ "phone": 1, "paired": { "number": 3, "door": DOOR } });
    answer(mac, ch, &hello, &paired);
    shown
}

/// Answer the hello of a phone that comes by its own door.
async fn greet(mac: &mut FakeMac) -> u32 {
    let (ch, hello) = request(mac, "session.hello").await;
    assert_eq!(hello["params"]["phone"], 1);
    assert_eq!(hello["params"].get("pair"), None);
    answer(mac, ch, &hello, &json!({ "phone": 1 }));
    ch
}

/// What `phone` comes to, while the Mac serves it with what's queued.
async fn served<T>(mac: &mut FakeMac, phone: impl Future<Output = T>) -> T {
    let mut phone = std::pin::pin!(phone);
    loop {
        tokio::select! {
            done = &mut phone => return done,
            seen = mac.next() => {
                assert!(!matches!(seen, Ok(Seen::Line(..))), "nobody answers {seen:?}");
            }
        }
    }
}

/// What `phone` comes to, while the Mac answers all it says with `{}`. It
/// counts the pings.
async fn answered<T>(mac: &mut FakeMac, pings: &mut u32, phone: impl Future<Output = T>) -> T {
    let mut phone = std::pin::pin!(phone);
    loop {
        let (ch, line) = tokio::select! {
            done = &mut phone => return done,
            line = mac.next_line() => line,
        };
        let said: Value = serde_json::from_str(&line).expect("JSON");
        answer(mac, ch, &said, &json!({}));
        *pings += u32::from(said["method"] == "session.ping");
    }
}

/// What `mac` does and what `phone` comes to, which takes both.
async fn both<A, B>(
    mac: &mut FakeMac,
    first: impl AsyncFnOnce(&mut FakeMac) -> A,
    phone: impl Future<Output = B>,
) -> (A, B) {
    let mut phone = std::pin::pin!(phone);
    let first = tokio::select! {
        done = first(mac) => done,
        _ = &mut phone => panic!("the phone was done before the Mac"),
    };
    (first, served(mac, phone).await)
}

/// A phone that's paired and connected by its own door, on that channel.
async fn paired(mac: &mut FakeMac, secret: PairingSecret) -> (FakePhone, Connected, u32) {
    let code = mac.code(secret);
    let asking = served(mac, Asking::start(code, "Test phone")).await;
    let asking = asking.expect("it's let in");
    let shown = asking.digits.clone();
    let (digits, phone) = both(mac, async |mac| confirm(mac, secret).await, asking.wait()).await;
    assert_eq!(digits, shown);
    let phone = phone.expect("it's paired");
    let (ch, connected) = both(mac, async |mac| greet(mac).await, phone.connect()).await;
    let connected = connected.expect("it's back");
    (phone, connected, ch)
}

#[tokio::test]
async fn a_phone_pairs_comes_back_and_calls() {
    let relay = Relay::start(&[PASS]).await;
    let secret = PairingSecret::new([1; 16]);
    let mut mac = mac(&relay, secret).await;
    let (phone, mut connected, ch) = paired(&mut mac, secret).await;
    assert_eq!(phone.number, 3);

    let call = connected.call("bot.list", json!({ "factory": "acme" }));
    let event = json!({ "jsonrpc": "2.0", "method": "event", "params": { "seq": 1 } });
    let (asked, bots) = both(
        &mut mac,
        async |mac| {
            let (ch, asked) = request(mac, "bot.list").await;
            mac.send(ch, &event.to_string());
            answer(mac, ch, &asked, &json!(["lead"]));
            asked
        },
        call,
    )
    .await;
    assert_eq!(asked["params"], json!({ "factory": "acme" }));
    assert_eq!(bots.unwrap(), json!(["lead"]));
    // What came before the answer isn't lost.
    assert_eq!(connected.next_event().await.unwrap(), event);

    let ((), refused) = both(
        &mut mac,
        async |mac| {
            let (ch, asked) = request(mac, "secret.set").await;
            let error = json!({ "code": 5, "message": "a phone can't call `secret.set`" });
            let line = json!({ "jsonrpc": "2.0", "id": asked["id"], "error": error });
            mac.send(ch, &line.to_string());
        },
        connected.call("secret.set", json!({})),
    )
    .await;
    let Err(PhoneError::Refused { code: 5, message }) = refused else {
        panic!("it got {refused:?}");
    };
    assert_eq!(message, "a phone can't call `secret.set`");

    mac.end(ch);
    let ended = served(&mut mac, connected.next_event()).await;
    let Err(PhoneError::Link(LinkError::Channel(Error::Closed))) = ended else {
        panic!("it got {ended:?}");
    };
}

/// The Mac ends a phone it hears no line from, so events don't stand in
/// for a ping; and the phone ends one that doesn't answer.
#[tokio::test]
async fn a_phone_pings_while_it_listens_and_leaves_a_mac_that_does_not_answer() {
    let relay = Relay::start(&[PASS]).await;
    let secret = PairingSecret::new([2; 16]);
    let mut mac = mac(&relay, secret).await;
    let (_, mut phone, ch) = paired(&mut mac, secret).await;
    tokio::time::pause();
    // While a thread works, time stands still but for `advance`.
    let (done, wait) = std::sync::mpsc::channel::<()>();
    let working = tokio::task::spawn_blocking(move || wait.recv());
    let mut pings = 0;
    for _ in 0..9 {
        tokio::time::advance(Duration::from_secs(7)).await;
        mac.send(ch, r#"{"jsonrpc":"2.0","method":"event"}"#);
        let event = answered(&mut mac, &mut pings, phone.next_event()).await;
        event.unwrap();
        // A ping it asked meanwhile is answered before this.
        let call = phone.call("me.get", json!({}));
        answered(&mut mac, &mut pings, call).await.unwrap();
    }
    assert_eq!(pings, 3, "in 63 seconds");

    drop(done);
    working.await.unwrap().unwrap_err();
    let ended = tokio::select! {
        ended = phone.next_event() => ended,
        // It takes the ping, and nothing else happens.
        () = async { while mac.next().await.is_ok() {} } => panic!("the relay is there"),
    };
    assert!(matches!(ended, Err(PhoneError::NotAnswering)), "{ended:?}");
}

async fn fake_phone(home: &Path, words: &[&str]) -> Output {
    let run = Command::new(env!("CARGO_BIN_EXE_forge-fake-phone"))
        .args(words)
        .env("FORGE_HOME", home)
        .kill_on_drop(true)
        .output();
    run.await.expect("it runs")
}

fn printed(run: &Output) -> &str {
    let error = String::from_utf8_lossy(&run.stderr);
    assert!(run.status.success(), "{error}");
    std::str::from_utf8(&run.stdout).expect("text")
}

#[tokio::test]
async fn the_binary_pairs_once_and_calls_after() {
    let home = tempfile::tempdir().unwrap();
    let relay = Relay::start(&[PASS]).await;
    let secret = PairingSecret::new([3; 16]);
    let mut mac = mac(&relay, secret).await;

    let code = mac.code(secret).to_string();
    let (digits, run) = both(
        &mut mac,
        async |mac| {
            let digits = confirm(mac, secret).await;
            greet(mac).await;
            digits
        },
        fake_phone(home.path(), &["pair", &code]),
    )
    .await;
    let (first, last) = digits.split_at(3);
    let shown =
        format!("This phone shows {first} {last}. Confirm it on the Mac.\nPaired as phone 3.\n");
    assert_eq!(printed(&run), shown);

    let folder = home.path().join("fake-phone");
    let mode = |path: &Path| path.metadata().unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&folder), 0o700);
    for file in folder.read_dir().unwrap() {
        assert_eq!(mode(&file.unwrap().path()), 0o600);
    }

    let ((), run) = both(
        &mut mac,
        async |mac| {
            greet(mac).await;
            let (ch, asked) = request(mac, "channel.history").await;
            assert_eq!(asked["params"], json!({ "limit": 2 }));
            answer(mac, ch, &asked, &json!({ "messages": [] }));
        },
        fake_phone(home.path(), &["call", "channel.history", r#"{"limit":2}"#]),
    )
    .await;
    let answer: Value = serde_json::from_str(printed(&run)).unwrap();
    assert_eq!(answer, json!({ "messages": [] }));
}

#[tokio::test]
async fn the_binary_prints_events_until_it_is_cut_off() {
    let home = tempfile::tempdir().unwrap();
    let relay = Relay::start(&[PASS]).await;
    let secret = PairingSecret::new([4; 16]);
    let mut mac = mac(&relay, secret).await;
    let (phone, connected, _) = paired(&mut mac, secret).await;
    phone.save(&home.path().join("fake-phone")).unwrap();
    drop(connected);

    let ((), run) = both(
        &mut mac,
        async |mac| {
            greet(mac).await;
            let (ch, asked) = request(mac, "session.subscribe").await;
            answer(mac, ch, &asked, &json!({}));
            mac.send(
                ch,
                r#"{"jsonrpc":"2.0","method":"event","params":{"seq":7}}"#,
            );
            mac.end(ch);
        },
        fake_phone(home.path(), &["listen", r#"{"factory":"acme"}"#]),
    )
    .await;
    assert!(!run.status.success());
    let out = String::from_utf8(run.stdout).unwrap();
    let event: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(event["params"]["seq"], 7);
    let error = String::from_utf8(run.stderr).unwrap();
    assert_eq!(error, "forge-fake-phone: the connection is closed\n");
}

/// Until the runs it started have ended, and nothing of others.
#[tokio::test]
async fn the_binary_posts_and_prints_the_reply_as_it_streams() {
    let home = tempfile::tempdir().unwrap();
    let relay = Relay::start(&[PASS]).await;
    let secret = PairingSecret::new([5; 16]);
    let mut mac = mac(&relay, secret).await;
    let (phone, connected, _) = paired(&mut mac, secret).await;
    phone.save(&home.path().join("fake-phone")).unwrap();
    drop(connected);

    let piece = |run: u64, text: &str| {
        let params = json!({ "run": run, "reply": 1, "text": text });
        json!({ "jsonrpc": "2.0", "method": "run.delta", "params": params }).to_string()
    };
    let end = |run: u64, kind: &str| {
        let params = json!({ "kind": kind, "data": { "run": run } });
        json!({ "jsonrpc": "2.0", "method": "event", "params": params }).to_string()
    };
    let ((), run) = both(
        &mut mac,
        async |mac| {
            greet(mac).await;
            let (ch, asked) = request(mac, "session.subscribe").await;
            assert_eq!(asked["params"], json!({ "deltas": true }));
            answer(mac, ch, &asked, &json!({}));
            let (ch, asked) = request(mac, "channel.post").await;
            let mut params = asked["params"].clone();
            let id = params["request_id"].take();
            let id = id.as_str().expect("an id");
            assert_eq!(
                id.split('-').map(str::len).collect::<Vec<_>>(),
                [8, 4, 4, 4, 12]
            );
            let expected = json!({ "channel": "all", "text": "@developer hi", "request_id": null });
            assert_eq!(params, expected);
            // It may come before the answer.
            mac.send(ch, &piece(7, "Hi "));
            answer(mac, ch, &asked, &json!({ "runs": [{ "number": 7 }] }));
            for line in [
                piece(8, "another's"),
                end(8, "run.completed"),
                end(7, "run.started"),
                piece(7, "there"),
                end(7, "run.completed"),
                piece(7, "."),
            ] {
                mac.send(ch, &line);
            }
        },
        fake_phone(home.path(), &["post", "all", "@developer hi"]),
    )
    .await;
    assert_eq!(printed(&run), "Hi there.\nrun #7 completed\n");
}

#[tokio::test]
async fn the_binary_says_what_is_wrong() {
    let home = tempfile::tempdir().unwrap();
    for (words, why) in [
        (&["pair", "FORGE2:AB"][..], "of another version"),
        (&["call", "me.get"], "this phone's files"),
        (&["sing"], "usage:"),
    ] {
        let run = fake_phone(home.path(), words).await;
        assert!(!run.status.success());
        let error = String::from_utf8(run.stderr).unwrap();
        assert!(error.contains(why), "{error}");
    }
    let run = fake_phone(Path::new(""), &["call", "me.get"]).await;
    let error = String::from_utf8(run.stderr).unwrap();
    assert!(error.contains("set FORGE_HOME"), "{error}");
}
