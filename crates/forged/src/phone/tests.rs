//! Pairing over a relay on this Mac, with made-up phones: every key, pass
//! and folder is made for its test, and the relay's address is the test's.
//!
//! The Mac's clock stands still until a test moves it, so the 2, 30 and 120
//! seconds pass when a test says so.

use super::link;
use super::paired::{Name, NewPhone, Paired};
use super::pairing::AttemptId;
use super::serving::Within;
use super::state::{Shared, Start, State};
use crate::daemon::{Daemon, DaemonConfig};
use crate::platform::notify::{Notice, Notices};
use crate::platform::secrets::Store;
use crate::routines::Here;
use crate::testing::config;
use forge_core::Clock;
use forge_phone::keys::{MacKey, Signs as _};
use forge_phone::link::{LinkError, PhoneLink};
use forge_phone::pairing::{PairingCode, PairingSecret};
use forge_phone::relay::{Hex, Pass, Why};
use forge_proto::{PhonePairAsks, PhonePairStarted, RpcError, code, method, phone as wire};
use forge_testkit::fake_phone::{Asking, FakePhone, PhoneError, mute, pairing_way};
use forge_testkit::relay::Relay;
use serde_json::json;
use std::fs::Permissions;
use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Duration;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpListener;
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use tokio::time::{sleep, timeout};

const PASS: Pass = Pass(Hex([0xa1; 32]));
const OVER: &str = "this pairing is over";
/// For what comes at once: a test that waits longer hangs.
const SOON: Duration = Duration::from_secs(20);

#[derive(Debug)]
struct At(AtomicI64);

impl Clock for At {
    fn now_ms(&self) -> i64 {
        self.0.load(Ordering::SeqCst)
    }
}

/// A forged with a home and a clock of its own, near a relay.
struct Mac {
    relay: Relay,
    clock: Arc<At>,
    daemon: Arc<Daemon>,
    keeping: JoinHandle<()>,
    told: Notices,
    noticed: UnboundedReceiver<Notice>,
    home: tempfile::TempDir,
}

impl Mac {
    async fn new() -> Self {
        Self::with(|_| {}).await
    }

    /// One whose home `setup` changed first.
    async fn with(setup: impl FnOnce(&Path)) -> Self {
        let home = tempfile::tempdir().unwrap();
        setup(home.path());
        let relay = Relay::start(&[PASS]).await;
        let clock = Arc::new(At(AtomicI64::new(1_800_000_000_000)));
        let (to, noticed) = unbounded_channel();
        let told = Notices::Told(to);
        let (daemon, keeping) = boot(home.path(), &clock, &told, Within::default()).await;
        Self {
            relay,
            clock,
            daemon,
            keeping,
            told,
            noticed,
            home,
        }
    }

    /// Stop as a forged that's killed does, and start again.
    async fn restart(&mut self, within: Within) {
        self.keeping.abort();
        let _ = (&mut self.keeping).await;
        let started = boot(self.home.path(), &self.clock, &self.told, within).await;
        (self.daemon, self.keeping) = started;
    }

    fn shared(&self) -> &Arc<Shared> {
        self.daemon.phones.shared.as_ref().unwrap()
    }

    /// `seconds` pass.
    fn later(&self, seconds: i64) {
        self.clock.0.fetch_add(seconds * 1000, Ordering::SeqCst);
        self.shared().changed.notify_one();
    }

    async fn start(&self) -> Result<Started, RpcError> {
        let relay = self.relay.named().to_string();
        let pass = PASS.0.to_string();
        let started = self.daemon.phones.start(Some(&relay), Some(&pass)).await?;
        Ok(Started::of(started))
    }

    /// A phone that asks in a new pairing.
    async fn asked(&self, name: &str) -> (Started, Asks, PhonePairAsks) {
        let started = self.start().await.unwrap();
        let asking = ask(&started.code, name).await;
        let asks = timeout(SOON, self.daemon.phones.asks(&started.id)).await;
        (started, asking, asks.expect("it asks").unwrap())
    }

    /// Say yes; what comes of it, once it does.
    fn yes(&self, id: &str) -> Yes {
        let (daemon, id) = (Arc::clone(&self.daemon), id.to_string());
        tokio::spawn(async move {
            let confirmed = daemon.phones.confirm(&id, true).await?;
            Ok(confirmed.number)
        })
    }

    async fn paired(&self) -> FakePhone {
        let (started, asking, _) = self.asked("iPhone 15").await;
        let yes = self.yes(&started.id);
        let phone = asking.wait().await.unwrap();
        phone.connect().await.unwrap();
        assert_eq!(came_of(yes).await, Ok(Some(1)));
        phone
    }

    fn file(&self) -> Paired {
        Paired::open(self.home.path()).unwrap()
    }

    /// The numbers in `phone.toml`, each with whether it came back.
    fn numbers(&self) -> Vec<(u32, bool)> {
        let file = self.file();
        let phones = file.phones().iter();
        phones.map(|p| (p.number, p.seen.is_some())).collect()
    }

    fn has_keys(&self) -> bool {
        let secrets = Store::files(self.home.path());
        secrets.get("phone/mac-key").unwrap().is_some()
    }

    /// Whether forged may write in its folder. Without that, `phone.toml`
    /// can't be put in place of the one before.
    fn may_write(&self, may: bool) {
        let mode = if may { 0o700 } else { 0o500 };
        std::fs::set_permissions(self.home.path(), Permissions::from_mode(mode)).unwrap();
    }
}

impl Drop for Mac {
    fn drop(&mut self) {
        self.may_write(true);
        self.keeping.abort();
    }
}

struct Started {
    id: String,
    code: PairingCode,
}

impl Started {
    fn of(started: PhonePairStarted) -> Self {
        Self {
            id: started.pairing,
            code: started.code.parse().unwrap(),
        }
    }
}

async fn boot(
    home: &Path,
    clock: &Arc<At>,
    notices: &Notices,
    within: Within,
) -> (Arc<Daemon>, JoinHandle<()>) {
    let cfg = DaemonConfig {
        here: Here {
            name: Some("studio.local".into()),
            clock: Arc::clone(clock) as Arc<dyn Clock>,
            ..Here::default()
        },
        notices: notices.clone(),
        ..config(home)
    };
    let daemon = Daemon::start(cfg).await.unwrap();
    let keeping = match &daemon.phones.shared {
        Ok(shared) => tokio::spawn(link::keep(Arc::clone(&daemon), Arc::clone(shared), within)),
        Err(_) => tokio::spawn(async {}),
    };
    (daemon, keeping)
}

/// Ask to be paired. The code is there a moment before the relay has heard
/// of its door, which a person with a phone never notices.
async fn ask(code: &PairingCode, name: &str) -> Asks {
    let asking = soon(async || match Asking::start(code.clone(), name).await {
        Err(PhoneError::Link(LinkError::Closed(Why::Door | Why::NoMac))) => None,
        asked => Some(asked.unwrap()),
    })
    .await;
    Asks {
        digits: asking.digits.clone(),
        // Its hello goes out while it waits for the answer.
        answer: tokio::spawn(asking.wait()),
    }
}

/// A phone that shows its digits and waits for your answer.
struct Asks {
    digits: String,
    answer: JoinHandle<Result<FakePhone, PhoneError>>,
}

impl Asks {
    async fn wait(self) -> Result<FakePhone, PhoneError> {
        let answer = timeout(SOON, self.answer).await;
        answer.expect("an answer").unwrap()
    }

    fn leave(self) {
        self.answer.abort();
    }
}

/// What `look` gives, once it does.
async fn soon<T>(look: impl AsyncFn() -> Option<T>) -> T {
    let found = async {
        loop {
            if let Some(found) = look().await {
                return found;
            }
            sleep(Duration::from_millis(5)).await;
        }
    };
    timeout(SOON, found).await.expect("it comes soon")
}

/// What the Mac refused a phone with.
fn refused<T: std::fmt::Debug>(said: Result<T, PhoneError>) -> (i64, String) {
    match said {
        Err(PhoneError::Refused { code, message }) => (code, message),
        said => panic!("not refused: {said:?}"),
    }
}

type Yes = JoinHandle<Result<Option<u32>, RpcError>>;

async fn came_of(yes: Yes) -> Result<Option<u32>, RpcError> {
    let done = timeout(SOON, yes).await;
    done.expect("something comes of it").unwrap()
}

fn why<T: std::fmt::Debug>(said: Result<T, RpcError>) -> String {
    said.unwrap_err().message
}

/// Put `count` phones that came back in `home`, paired through `relay`, and
/// the relay's pass.
pub(super) fn with_phones(home: &Path, relay: &str, count: u8) {
    let relay = relay.parse().unwrap();
    let mut paired = Paired::open(home).unwrap();
    let now = "2026-12-24T10:20:00Z".parse().unwrap();
    let store = Store::files(home);
    super::keys::Keys::for_pairing(&store, &paired).unwrap();
    super::pass::keep(&store, &relay, &PASS).unwrap();
    for door in 1..=count {
        let phone = NewPhone {
            name: Name::claimed("iPhone 15"),
            key: MacKey::generate().unwrap().public_key(),
            answer_key: None,
            door: Hex([door; 16]),
        };
        let number = paired.add(&relay, phone, now).unwrap();
        paired.saw(number, now).unwrap();
    }
}

// ------------------------------------------------------------- what works

#[tokio::test]
async fn a_phone_is_paired_once_its_digits_were_compared_and_its_back() {
    let mut mac = Mac::new().await;
    let (started, asking, asks) = mac.asked("iPhone 15\u{1b}[2J").await;
    assert_eq!(asks.name, "iPhone 15[2J");
    assert_eq!(asks.digits, asking.digits);
    assert_eq!(mac.numbers(), [], "nobody is let in before your yes");

    let yes = mac.yes(&started.id);
    let phone = asking.wait().await.unwrap();
    assert_eq!(phone.number, 1);
    assert_eq!(mac.numbers(), [(1, false)]);
    assert!(!yes.is_finished(), "it isn't paired before it's back");
    mac.noticed.try_recv().unwrap_err();
    let said = "you said yes already; the phone has 30 seconds to come back";
    for second in [true, false] {
        let answer = mac.daemon.phones.confirm(&started.id, second).await;
        assert_eq!(why(answer), said);
    }

    let connected = phone.connect().await.unwrap();
    assert_eq!(came_of(yes).await, Ok(Some(1)));
    assert_eq!(mac.numbers(), [(1, true)]);
    let notice = timeout(SOON, mac.noticed.recv()).await.unwrap().unwrap();
    assert_eq!(notice.body, "A phone was paired with Forge (phone 1)");

    // It's let in again, also by a forged that starts again.
    connected.close().await;
    phone.connect().await.unwrap();
    mac.restart(Within::default()).await;
    soon(async || phone.connect().await.ok()).await;
    assert_eq!(why(mac.daemon.phones.asks(&started.id).await), OVER);
}

#[tokio::test]
async fn the_second_phone_needs_no_relay_and_no_pass_and_the_first_stays() {
    let mac = Mac::new().await;
    let first = mac.paired().await;
    let started = mac.daemon.phones.start(None, None).await.unwrap();
    let started = Started::of(started);
    let asking = ask(&started.code, "iPad").await;
    mac.daemon.phones.asks(&started.id).await.unwrap();
    let yes = mac.yes(&started.id);
    let second = asking.wait().await.unwrap();
    second.connect().await.unwrap();
    assert_eq!(came_of(yes).await, Ok(Some(2)));
    first.connect().await.unwrap();
    assert_eq!(mac.numbers(), [(1, true), (2, true)]);
}

/// Its hello comes after forged looked who asks, and before it waits.
#[tokio::test]
async fn a_phone_that_asks_just_before_the_wait_isnt_missed() {
    let mac = Mac::new().await;
    let started = mac.start().await.unwrap();
    let id = AttemptId::named(&started.id).unwrap();
    let asks = async || {
        let asks = move |state: &mut State, now| state.asks(id, now);
        mac.shared().with(asks).await.unwrap()
    };
    let progress = asks().await.expect_err("nobody asks yet");
    let _asking = ask(&started.code, "iPhone 15").await;
    soon(async || asks().await.ok()).await;
    let went_on = timeout(SOON, super::went_on(progress)).await;
    went_on.expect("the hello was missed").unwrap();
}

// ---------------------------------------------------- what a phone may call

/// Reads come with the next step. Until then a phone that's paired gets its
/// hello answered, and no list lets it pair another.
#[tokio::test]
async fn a_paired_phone_can_call_nothing_but_hello() {
    let mac = Mac::new().await;
    let phone = mac.paired().await;
    let mut connected = phone.connect().await.unwrap();
    let but_hello = method::ALL.iter().filter(|name| **name != method::HELLO);
    for name in but_hello.chain(&["phone.remove", "no.method"]) {
        let (code, why) = refused(connected.call(name, json!({})).await);
        assert_eq!(code, code::FORBIDDEN, "{name}");
        assert!(why.contains(name), "{why}");
    }
    assert_eq!(wire::access(method::PHONE_PAIR_START), None);
}

#[tokio::test]
async fn a_phone_says_hello_before_anything_else() {
    let mac = Mac::new().await;
    let phone = mac.paired().await;
    let run_list = r#"{"jsonrpc":"2.0","id":4,"method":"run.list"}"#;
    let said = answer_to(&phone, run_list).await;
    assert!(said.contains("say session.hello first"), "{said}");
}

/// Whoever learned a paired phone's door still hasn't its key: the
/// handshake refuses them, before anything they say is read.
#[tokio::test]
async fn another_key_at_a_phones_door_gets_no_answer() {
    let mac = Mac::new().await;
    let phone = mac.paired().await;
    let said = async {
        let key = Arc::new(MacKey::generate().unwrap());
        let mut link = PhoneLink::connect(phone.way(), "a test", key).await?;
        let hello = json!({ "jsonrpc": "2.0", "id": 1, "method": "session.hello",
            "params": { "client": "forge-ios/test", "phone": 1 } });
        // The phone's end is done first, and may send before it's refused.
        let _ = link.send_line(&hello.to_string());
        link.next_line().await
    };
    let refused = timeout(SOON, said).await.unwrap().unwrap_err();
    let is_refused = matches!(refused, LinkError::Channel(_) | LinkError::Closed(_));
    assert!(is_refused, "{refused:?}");
    phone.connect().await.unwrap();
}

/// What the Mac answers `first`, the first line of `phone` by its own door.
async fn answer_to(phone: &FakePhone, first: &str) -> String {
    let home = tempfile::tempdir().unwrap();
    phone.save(home.path()).unwrap();
    let key = std::fs::read(home.path().join("connection.pk8")).unwrap();
    let key = Arc::new(MacKey::from_pkcs8(&key).unwrap());
    let mut link = PhoneLink::connect(phone.way(), "a test", key)
        .await
        .unwrap();
    link.send_line(first).unwrap();
    link.next_line().await.unwrap()
}

#[tokio::test]
async fn any_line_but_the_hello_ends_a_pairing() {
    let mac = Mac::new().await;
    let started = mac.start().await.unwrap();
    let id = started.id.clone();
    let daemon = Arc::clone(&mac.daemon);
    let waiting = tokio::spawn(async move { daemon.phones.asks(&id).await });
    let way = pairing_way(&started.code);
    let mut link = soon(async || {
        let key = Arc::new(MacKey::generate().unwrap());
        PhoneLink::connect(&way, "a test", key).await.ok()
    })
    .await;
    link.send_line(r#"{"jsonrpc":"2.0","id":1,"method":"run.list","params":{}}"#)
        .unwrap();
    let said = link.next_line().await.unwrap();
    assert!(said.contains("say session.hello first"), "{said}");
    assert!(why(waiting.await.unwrap()).contains("couldn't be paired"));
    assert_eq!(mac.numbers(), []);
}

// ------------------------------------------------------ before there's a code

#[tokio::test]
async fn without_a_relay_nothing_starts_and_no_key_is_made() {
    let mac = Mac::new().await;
    let pass = PASS.0.to_string();
    let refused = mac.daemon.phones.start(None, Some(&pass)).await;
    assert_eq!(
        why(refused),
        "no relay yet; name one with forge phone pair --relay <address>"
    );
    assert!(!mac.home.path().join("secrets").exists());
    let bad = mac.daemon.phones.start(Some("https://relay.example"), None);
    assert_eq!(bad.await.unwrap_err().code, code::INVALID_PARAMS);
}

#[tokio::test]
async fn a_relay_without_a_pass_asks_for_one() {
    let mac = Mac::new().await;
    let relay = mac.relay.named().to_string();
    let refused = mac.daemon.phones.start(Some(&relay), None).await;
    let needs = refused.unwrap_err().data;
    assert_eq!(needs, Some(json!({ "needs_pass_for": relay })));
    let typed = "not a pass at all";
    let refused = mac.daemon.phones.start(Some(&relay), Some(typed)).await;
    let refused = refused.unwrap_err();
    assert_eq!(refused.code, code::INVALID_PARAMS);
    assert!(!refused.message.contains(typed));
}

#[tokio::test]
async fn a_pass_the_relay_refuses_is_said_and_not_kept() {
    let mac = Mac::new().await;
    let relay = mac.relay.named();
    let wrong = Pass(Hex([0xb2; 32]));
    let named = relay.to_string();
    let typed = wrong.0.to_string();
    let refused = mac.daemon.phones.start(Some(&named), Some(&typed)).await;
    assert_eq!(why(refused), format!("{relay} refused the pass"));
    let store = Store::files(mac.home.path());
    assert_eq!(super::pass::read(&store, &relay).unwrap(), None);
    assert!(!mac.has_keys());
    // One that's kept and refused can be typed again.
    super::pass::keep(&store, &relay, &wrong).unwrap();
    let refused = mac.daemon.phones.start(Some(&named), None).await;
    assert_eq!(
        refused.unwrap_err().data,
        Some(json!({ "needs_pass_for": named }))
    );
    mac.start().await.unwrap();
}

/// Whoever listens at a mistyped address isn't told the pass.
#[tokio::test]
async fn what_isnt_a_relay_gets_no_pass() {
    let mac = Mac::new().await;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = listener.local_addr().unwrap().to_string();
    let heard = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut head = vec![0; 4096];
        let length = stream.read(&mut head).await.unwrap();
        let answer = "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}";
        stream.write_all(answer.as_bytes()).await.unwrap();
        (
            listener,
            String::from_utf8_lossy(&head[..length]).to_string(),
        )
    });
    let pass = PASS.0.to_string();
    let refused = mac.daemon.phones.start(Some(&at), Some(&pass)).await;
    assert!(why(refused).contains("doesn't answer as a relay"));
    let (listener, asked) = heard.await.unwrap();
    assert!(asked.starts_with("GET /v1/health "), "{asked}");
    assert!(!asked.contains(&pass));
    let again = timeout(Duration::from_millis(50), listener.accept()).await;
    assert!(again.is_err(), "it isn't asked for more");
    drop(listener);
    let nobody = mac.daemon.phones.start(Some(&at), Some(&pass)).await;
    assert!(why(nobody).contains("doesn't answer as a relay"));
}

#[tokio::test]
async fn a_ninth_phone_and_another_relay_are_refused_before_anything_is_sent() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = listener.local_addr().unwrap().to_string();
    let mac = Mac::with(|home| with_phones(home, &at, 8)).await;
    // Off, or forged connects for the phones that are paired.
    mac.keeping.abort();
    let full = mac.daemon.phones.start(None, None).await;
    assert_eq!(why(full), "8 phones are paired; remove one first");

    let theirs = "relay.example";
    let mac = Mac::with(|home| with_phones(home, theirs, 1)).await;
    mac.keeping.abort();
    let pass = PASS.0.to_string();
    let other = mac.daemon.phones.start(Some(&at), Some(&pass)).await;
    assert_eq!(why(other), OTHER_RELAY);
    let asked = timeout(Duration::from_millis(50), listener.accept()).await;
    assert!(asked.is_err(), "nobody was asked anything");
}

const OTHER_RELAY: &str = "the paired phones use another relay; remove them first";

/// A phone may be paired while the relay for the next one is asked whether
/// it's one.
#[tokio::test]
async fn a_pairing_that_starts_late_leaves_the_paired_phones_their_pass() {
    let theirs = "127.0.0.1:9";
    let mac = Mac::with(|home| with_phones(home, theirs, 1)).await;
    let (done, begun) = oneshot::channel();
    let start = Start {
        relay: mac.relay.named(),
        typed: Some(PASS),
        done,
    };
    mac.shared().with(|state, _| state.ask_for(start)).await;
    let refused = timeout(SOON, begun).await.unwrap().unwrap();
    assert_eq!(refused.err().unwrap().to_string(), OTHER_RELAY);
    let store = Store::files(mac.home.path());
    let kept = super::pass::read(&store, &theirs.parse().unwrap());
    assert_eq!(kept.unwrap(), Some(PASS));
}

/// It serves no phone then, and does everything else.
#[tokio::test]
async fn a_phone_toml_that_doesnt_read_pairs_nobody() {
    let broken = |home: &Path| {
        let file = home.join("phone.toml");
        std::fs::write(&file, "relay = 5\n").unwrap();
        std::fs::set_permissions(&file, Permissions::from_mode(0o600)).unwrap();
    };
    let mac = Mac::with(broken).await;
    let relay = mac.relay.named().to_string();
    let refused = mac.daemon.phones.start(Some(&relay), None).await;
    assert_eq!(why(refused), "phone.toml doesn't read at line 1");
    let text = std::fs::read_to_string(mac.home.path().join("phone.toml"));
    assert_eq!(text.unwrap(), "relay = 5\n");
}

// ---------------------------------------------------------- how one ends

/// The door stays open for it: with the door the relay closes the socket.
#[tokio::test]
async fn a_refused_phone_reads_why() {
    let mac = Mac::new().await;
    let (started, asking, _) = mac.asked("iPhone 15").await;
    let no = mac.daemon.phones.confirm(&started.id, false).await;
    assert_eq!(no.unwrap().number, None);
    let said = refused(asking.wait().await);
    assert_eq!(
        said,
        (code::FORBIDDEN, "pairing was refused on the Mac".into())
    );

    let (_, asking, _) = mac.asked("iPhone 15").await;
    mac.later(120);
    let said = refused(asking.wait().await);
    assert_eq!(said.1, "nobody confirmed on the Mac in time");

    let started = mac.start().await.unwrap();
    // The door comes from the secret, so it's the hello alone that's wrong.
    let id = started.id.clone();
    let daemon = Arc::clone(&mac.daemon);
    let waiting = tokio::spawn(async move { daemon.phones.asks(&id).await });
    let said = with_another_secret(&started.code).await;
    assert!(
        said.contains(
            "this pairing code is used up or wrong; make a new one with forge phone pair"
        ),
        "{said}"
    );
    assert!(why(waiting.await.unwrap()).contains("couldn't be paired"));
    assert_eq!(mac.numbers(), []);
}

async fn with_another_secret(code: &PairingCode) -> String {
    let way = pairing_way(code);
    let mut link = soon(async || {
        let key = Arc::new(MacKey::generate().unwrap());
        PhoneLink::connect(&way, "a test", key).await.ok()
    })
    .await;
    let secret = PairingSecret::generate().unwrap().to_hex().to_string();
    let hello = json!({ "jsonrpc": "2.0", "id": 1, "method": "session.hello", "params": {
        "client": "forge-ios/test", "phone": 1, "pair": { "secret": secret, "name": "x" } } });
    link.send_line(&hello.to_string()).unwrap();
    link.next_line().await.unwrap()
}

#[tokio::test]
async fn a_code_nobody_used_ends_after_120_seconds() {
    let mac = Mac::new().await;
    let started = mac.start().await.unwrap();
    let (daemon, id) = (Arc::clone(&mac.daemon), started.id.clone());
    let waiting = tokio::spawn(async move { daemon.phones.asks(&id).await });
    // Until it waits, a pairing that ends is just over.
    soon(async || {
        let is_waited_on = mac.shared().with(|state, _| state.is_waited_on());
        is_waited_on.await.then_some(())
    })
    .await;
    mac.later(120);
    assert_eq!(why(waiting.await.unwrap()), "the time is up; start again");
    let late = soon(async || Asking::start(started.code.clone(), "x").await.err()).await;
    assert!(
        matches!(late, PhoneError::Link(LinkError::Closed(_))),
        "{late:?}"
    );
    soon(async || (!mac.has_keys()).then_some(())).await;
}

/// The relay lets the newer socket in and so throws the first out: forged
/// takes neither.
#[tokio::test]
async fn nobody_comes_in_by_a_used_door() {
    let mac = Mac::new().await;
    let (started, asking, _) = mac.asked("iPhone 15").await;
    let why_second = mute(&pairing_way(&started.code)).await;
    // By forged's `close`, or by its door, which goes with the pairing.
    assert!(matches!(why_second, Some(Why::Closed | Why::Door)));
    refuses_yes(&mac, &started.id).await;
    asking.wait().await.unwrap_err();
    assert_eq!(mac.numbers(), []);
}

async fn refuses_yes(mac: &Mac, id: &str) {
    let gone = async || {
        let over = mac.daemon.phones.asks(id).await.is_err();
        over.then_some(())
    };
    soon(gone).await;
    assert_eq!(why(mac.daemon.phones.confirm(id, true).await), OVER);
}

#[tokio::test]
async fn a_yes_after_the_phone_left_pairs_nobody() {
    let mac = Mac::new().await;
    let (started, asking, _) = mac.asked("iPhone 15").await;
    asking.leave();
    refuses_yes(&mac, &started.id).await;
    assert_eq!(mac.numbers(), []);
}

#[tokio::test]
async fn an_answer_names_the_open_pairing_or_does_nothing() {
    let mac = Mac::new().await;
    let (first, _asking, _) = mac.asked("the first").await;
    let (second, asking, _) = mac.asked("the second").await;
    let phones = &mac.daemon.phones;
    for id in [&first.id, &"0".repeat(32), "no id"] {
        assert_eq!(why(phones.asks(id).await), OVER, "{id}");
        assert_eq!(why(phones.confirm(id, true).await), OVER, "{id}");
        assert_eq!(why(phones.confirm(id, false).await), OVER, "{id}");
        assert_eq!(why(phones.cancel(id).await), OVER, "{id}");
    }
    assert_eq!(phones.asks(&second.id).await.unwrap().name, "the second");
    let yes = mac.yes(&second.id);
    asking.wait().await.unwrap().connect().await.unwrap();
    assert_eq!(came_of(yes).await, Ok(Some(1)));
}

#[tokio::test]
async fn a_yes_before_a_phone_asks_does_nothing() {
    let mac = Mac::new().await;
    let started = mac.start().await.unwrap();
    let early = came_of(mac.yes(&started.id)).await;
    assert_eq!(why(early), "no phone asks to be paired yet");
    // It's still open: a phone may ask, and is told that you ended it.
    let asking = ask(&started.code, "iPhone 15").await;
    mac.daemon.phones.asks(&started.id).await.unwrap();
    mac.daemon.phones.cancel(&started.id).await.unwrap();
    assert_eq!(
        refused(asking.wait().await).1,
        "pairing was refused on the Mac"
    );
    assert_eq!(mac.numbers(), []);
}

/// To start again at once would close the door it's on its way by.
#[tokio::test]
async fn starting_again_lets_the_refusal_before_arrive() {
    let mac = Mac::new().await;
    let (first, asking, _) = mac.asked("iPhone 15").await;
    let id = AttemptId::named(&first.id).unwrap();
    let (done, begun) = oneshot::channel();
    let start = Start {
        relay: mac.relay.named(),
        typed: Some(PASS),
        done,
    };
    let at_once = move |state: &mut State, now| {
        state.confirm(id, false, now).unwrap();
        state.ask_for(start);
        state.next_start(now).is_some()
    };
    let is_started = mac.shared().with(at_once).await;
    assert!(!is_started, "the refusal is still on its way");
    let said = refused(asking.wait().await);
    assert_eq!(said.1, "pairing was refused on the Mac");
    let again = timeout(SOON, begun).await.unwrap().unwrap();
    ask(&again.ok().unwrap().code, "iPhone 15").await;
}

/// Else it looks over and over for as long as a refusal is on its way.
#[tokio::test]
async fn the_link_is_rung_only_when_something_changed() {
    let mut mac = Mac::new().await;
    let (first, _asking, _) = mac.asked("iPhone 15").await;
    // Without the link, nobody else takes the ring.
    mac.keeping.abort();
    let _ = (&mut mac.keeping).await;
    let shared = mac.shared();
    let is_rung = async || {
        let rung = timeout(Duration::ZERO, shared.changed.notified()).await;
        rung.is_ok()
    };
    is_rung().await;
    let id = AttemptId::named(&first.id).unwrap();
    let (done, _begun) = oneshot::channel();
    let start = Start {
        relay: mac.relay.named(),
        typed: Some(PASS),
        done,
    };
    let no = move |state: &mut State, now| state.confirm(id, false, now).map(drop);
    shared.with(no).await.unwrap();
    assert!(is_rung().await, "there's an answer to send");
    shared.with(|state, _| state.ask_for(start)).await;
    assert!(is_rung().await, "somebody wants to start");
    let is_started = shared.with(|state, now| state.next_start(now).is_some());
    assert!(!is_started.await, "the refusal is still on its way");
    assert!(!is_rung().await, "nothing changed");
}

// ------------------------------------------------------ a phone that's away

#[tokio::test]
async fn a_phone_that_doesnt_come_back_is_removed_again() {
    let mut mac = Mac::new().await;
    let (started, asking, _) = mac.asked("iPhone 15").await;
    let yes = mac.yes(&started.id);
    let phone = asking.wait().await.unwrap();
    mac.later(29);
    assert_eq!(mac.numbers(), [(1, false)]);
    mac.later(1);
    assert_eq!(
        why(came_of(yes).await),
        "the phone didn't come back; start again"
    );
    assert_eq!(mac.numbers(), []);
    phone.connect().await.unwrap_err();
    mac.noticed.try_recv().unwrap_err();
    assert!(!mac.has_keys());
}

#[tokio::test]
async fn a_phone_that_cant_be_removed_is_shut_out_and_tried_again() {
    let mac = Mac::new().await;
    let (started, asking, _) = mac.asked("iPhone 15").await;
    let yes = mac.yes(&started.id);
    let phone = asking.wait().await.unwrap();
    mac.may_write(false);
    mac.later(30);
    // The relay has its door no more, whatever forged would say to it.
    let shut_out = async || match phone.connect().await.unwrap_err() {
        PhoneError::Link(LinkError::Closed(Why::Door)) => Some(()),
        _ => None,
    };
    soon(shut_out).await;
    assert_eq!(mac.numbers(), [(1, false)]);
    assert!(!yes.is_finished(), "it isn't said before it's done");
    let refused = why(mac.start().await.map(|started| started.id));
    assert_eq!(
        refused,
        "the phone that didn't come back can't be removed yet; try again"
    );
    // Tried again by itself, a second later: nothing else happens now.
    sleep(Duration::from_millis(100)).await;
    mac.may_write(true);
    assert_eq!(
        why(came_of(yes).await),
        "the phone didn't come back; start again"
    );
    assert_eq!(mac.numbers(), []);
}

/// Said to be paired, it would be removed by a forged that starts again.
#[tokio::test]
async fn a_phone_isnt_paired_before_its_coming_is_saved() {
    let mac = Mac::new().await;
    let (started, asking, _) = mac.asked("iPhone 15").await;
    let yes = mac.yes(&started.id);
    let phone = asking.wait().await.unwrap();
    mac.may_write(false);
    phone.connect().await.unwrap_err();
    assert!(!yes.is_finished());
    mac.may_write(true);
    phone.connect().await.unwrap();
    assert_eq!(came_of(yes).await, Ok(Some(1)));
    assert_eq!(mac.numbers(), [(1, true)]);
}

/// A phone a stopped forged said yes to, and didn't see come back.
async fn cut_off(mac: &mut Mac) -> (FakePhone, String) {
    let (started, asking, _) = mac.asked("iPhone 15").await;
    let yes = mac.yes(&started.id);
    let phone = asking.wait().await.unwrap();
    yes.abort();
    mac.restart(Within::default()).await;
    // Its 30 seconds begin once its door is open.
    let opened = async || {
        let is_open = mac.shared().with(|state, _| state.is_waited_for(1));
        is_open.await.then_some(())
    };
    soon(opened).await;
    (phone, started.id)
}

#[tokio::test]
async fn after_a_restart_a_new_phone_has_30_seconds_to_come_back() {
    let mut mac = Mac::new().await;
    let (phone, id) = cut_off(&mut mac).await;
    assert_eq!(why(mac.daemon.phones.confirm(&id, true).await), OVER);
    mac.later(29);
    phone.connect().await.unwrap();
    assert_eq!(mac.numbers(), [(1, true)]);
    let notice = timeout(SOON, mac.noticed.recv()).await.unwrap().unwrap();
    assert!(notice.body.contains("phone 1"));
    mac.later(60);
    phone.connect().await.unwrap();
}

#[tokio::test]
async fn after_a_restart_a_phone_that_stays_away_is_removed() {
    let mut mac = Mac::new().await;
    let (phone, _) = cut_off(&mut mac).await;
    mac.may_write(false);
    mac.later(30);
    phone.connect().await.unwrap_err();
    assert_eq!(mac.numbers(), [(1, false)]);
    mac.may_write(true);
    mac.later(1);
    soon(async || mac.numbers().is_empty().then_some(())).await;
    soon(async || (!mac.has_keys()).then_some(())).await;
    phone.connect().await.unwrap_err();
}

/// The way on after a restart cut a pairing off, before the 30 seconds.
#[tokio::test]
async fn starting_again_after_a_restart_removes_the_phone_before() {
    let mut mac = Mac::new().await;
    let (phone, _) = cut_off(&mut mac).await;
    let (started, asking, _) = mac.asked("iPhone 15").await;
    assert_eq!(mac.numbers(), []);
    let yes = mac.yes(&started.id);
    let again = asking.wait().await.unwrap();
    phone.connect().await.unwrap_err();
    again.connect().await.unwrap();
    assert_eq!(came_of(yes).await, Ok(Some(2)));
}

// ------------------------------------------------------------- deadlines

const SHORT: Duration = Duration::from_millis(200);

#[tokio::test]
async fn a_channel_that_says_nothing_is_closed_by_either_door() {
    let mut mac = Mac::new().await;
    let phone = mac.paired().await;
    let within = |begin, silence| Within { begin, silence };
    mac.restart(within(SHORT, SOON)).await;
    soon(async || phone.connect().await.ok()).await;
    // Not even TLS.
    let muted = async |way| timeout(SOON, mute(way)).await.expect("it's closed");
    assert_eq!(muted(phone.way()).await, Some(Why::Closed));
    let started = Started::of(mac.daemon.phones.start(None, None).await.unwrap());
    let pairing = pairing_way(&started.code);
    let closed = async || Some(muted(&pairing).await).filter(|why| *why != Some(Why::Door));
    assert_eq!(soon(closed).await, Some(Why::Closed));
    // TLS and no hello.
    let key = Arc::new(MacKey::generate().unwrap());
    let mut link = PhoneLink::connect(&pairing, "a test", key).await.unwrap();
    let ended = timeout(SOON, link.next_line()).await.unwrap();
    assert_eq!(ended, Err(LinkError::Closed(Why::Closed)));
    // The code is still good: nobody said anything.
    ask(&started.code, "iPad").await;

    // A hello, and then nothing.
    mac.restart(within(SOON, SHORT)).await;
    let mut connected = soon(async || phone.connect().await.ok()).await;
    let ended = timeout(SOON, connected.next_event()).await.unwrap();
    let is_closed = matches!(ended, Err(PhoneError::Link(LinkError::Closed(Why::Closed))));
    assert!(is_closed, "{ended:?}");
}
