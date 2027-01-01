//! `pixelbots phone pair`'s own steps through forged's socket, a relay on this
//! Mac and a made-up phone (docs/spec-relay.md §4.5, §5.9). Every key, pass
//! and address is made here.

use crate::harness::{Daemon, WAIT, eventually};
use forge::Client;
use forge::pairing::{PairError, Person, pair};
use forge_phone::link::LinkError;
use forge_phone::pairing::PairingCode;
use forge_phone::relay::{Hex, Pass, Why};
use forge_proto::{PhonePairAsks, method};
use forge_testkit::fake_phone::{Asking, FakePhone, PhoneError};
use forge_testkit::relay::Relay;
use serde_json::json;
use std::io;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use tokio::task::JoinHandle;
use tokio::time::{sleep, timeout};

pub const PASS: Pass = Pass(Hex([0xa1; 32]));

/// Someone at the Mac with a phone in hand, which asks as soon as the code
/// is there.
struct You {
    /// What's answered once the digits are the same.
    agrees: bool,
    /// The phone comes back by its own door when it's let in.
    comes_back: bool,
    /// What the phone shows.
    digits: Arc<Mutex<String>>,
    phone: UnboundedSender<JoinHandle<Result<FakePhone, PhoneError>>>,
    /// The relays whose pass was asked for.
    passes: Vec<String>,
}

impl Person for You {
    fn pass(&mut self, relay: &str, _why: &str) -> io::Result<String> {
        self.passes.push(relay.to_string());
        Ok(PASS.0.to_string())
    }

    fn show(&mut self, code: &str) {
        let (digits, comes_back) = (Arc::clone(&self.digits), self.comes_back);
        let code = code.parse().expect("a pairing code");
        let phone = tokio::spawn(async move {
            let asking = ask(&code).await?;
            digits.lock().expect("digits").clone_from(&asking.digits);
            let phone = asking.wait().await?;
            if comes_back {
                phone.connect().await?;
            }
            Ok(phone)
        });
        self.phone.send(phone).expect("the test waits for it");
    }

    fn is_theirs(&mut self, asks: &PhonePairAsks) -> io::Result<bool> {
        assert_eq!(asks.name, "iPhone 15");
        assert_eq!(asks.digits, *self.digits.lock().expect("digits"));
        Ok(self.agrees)
    }
}

/// Ask to be paired, once the relay has heard of the door.
async fn ask(code: &PairingCode) -> Result<Asking, PhoneError> {
    loop {
        match Asking::start(code.clone(), "iPhone 15").await {
            Err(PhoneError::Link(LinkError::Closed(Why::Door | Why::NoMac))) => {
                sleep(Duration::from_millis(5)).await;
            }
            asked => return asked,
        }
    }
}

type Paired = Result<Option<u32>, PairError>;
type Phone = Result<FakePhone, PhoneError>;

/// Pair a phone through `relay`: what came of it at the Mac, the relays
/// whose pass was asked for, and the phone.
fn start(
    client: Client,
    relay: &Relay,
    agrees: bool,
    comes_back: bool,
) -> (JoinHandle<(Paired, Vec<String>)>, JoinHandle<Phone>) {
    let (phone, mut phones) = unbounded_channel();
    let mut you = You {
        agrees,
        comes_back,
        digits: Arc::default(),
        phone,
        passes: Vec::new(),
    };
    let relay = relay.named().to_string();
    let at_the_mac = tokio::spawn(async move {
        let paired = pair(&client, Some(relay), &mut you).await;
        (paired, you.passes)
    });
    let in_hand =
        tokio::spawn(async move { phones.recv().await.expect("a code").await.expect("asked") });
    (at_the_mac, in_hand)
}

/// A phone that was paired through `relay`, the first.
pub async fn paired_phone(d: &Daemon, relay: &Relay) -> FakePhone {
    paired_as(1, d, relay).await
}

/// A phone that was paired through `relay` and got this number.
pub async fn paired_as(number: u32, d: &Daemon, relay: &Relay) -> FakePhone {
    let (at_the_mac, in_hand) = start(d.client().await, relay, true, true);
    let phone = done(in_hand).await.expect("let in");
    let (paired, _) = done(at_the_mac).await;
    assert_eq!(paired.expect("paired"), Some(number));
    phone
}

async fn done<T>(task: JoinHandle<T>) -> T {
    let done = timeout(WAIT, task).await.expect("in time");
    done.expect("it ended by itself")
}

/// The phones in `phone.toml`, each with whether it came back.
fn phones(d: &Daemon) -> Vec<bool> {
    let Ok(text) = std::fs::read_to_string(d.home.path().join("phone.toml")) else {
        return Vec::new();
    };
    let kept: toml::Table = text.parse().expect("TOML");
    let phones = kept.get("phone").and_then(toml::Value::as_array);
    let phones = phones.into_iter().flatten();
    phones.map(|phone| phone.get("seen").is_some()).collect()
}

fn has_keys(d: &Daemon) -> bool {
    d.home.path().join("secrets/phone/mac-key").exists()
}

#[tokio::test]
async fn a_phone_is_paired_and_let_in_again_after_a_restart() {
    let mut d = Daemon::start([]).await;
    let relay = Relay::start(&[PASS]).await;
    let (at_the_mac, in_hand) = start(d.client().await, &relay, true, true);
    let phone = done(in_hand).await.expect("let in");
    let (paired, passes) = done(at_the_mac).await;
    assert_eq!(paired.expect("paired"), Some(1));
    assert_eq!(passes, [relay.named().to_string()]);
    assert_eq!(phones(&d), [true]);
    assert!(has_keys(&d));

    d.restart().await;
    let mut connected = eventually("it's let in again", async || phone.connect().await.ok()).await;
    let boards = connected.call(method::BOARD_LIST, json!({})).await;
    boards.expect("it's read");
    for (call, why) in [
        (method::CARD_MOVE, "a phone can't call `card.move`"),
        (method::CHANNEL_POST, "a phone's write needs a request_id"),
        (method::DAEMON_STATUS, "a phone can't call `daemon.status`"),
        (
            method::PHONE_PAIR_START,
            "a phone can't call `phone.pair.start`",
        ),
    ] {
        let said = connected.call(call, json!({})).await;
        let said = said.expect_err(call).to_string();
        assert!(said.ends_with(why), "{said}");
    }
    d.stop().await;
}

#[tokio::test]
async fn a_phone_you_refuse_leaves_nothing_behind() {
    let mut d = Daemon::start([]).await;
    let relay = Relay::start(&[PASS]).await;
    let (at_the_mac, in_hand) = start(d.client().await, &relay, false, true);
    assert_eq!(done(at_the_mac).await.0.expect("answered"), None);
    let why = done(in_hand).await.expect_err("refused").to_string();
    assert!(why.ends_with("pairing was refused on the Mac"), "{why}");
    assert_eq!(phones(&d), [false; 0]);
    eventually("the keys are gone", async || (!has_keys(&d)).then_some(())).await;
    d.stop().await;
}

/// It was let in, and forged stopped before it came back (§4.5, step 7).
#[tokio::test]
async fn a_phone_can_still_come_back_after_a_restart() {
    let mut d = Daemon::start([]).await;
    let relay = Relay::start(&[PASS]).await;
    let (at_the_mac, in_hand) = start(d.client().await, &relay, true, false);
    let phone = done(in_hand).await.expect("let in");
    assert!(!at_the_mac.is_finished(), "it isn't back");
    assert_eq!(phones(&d), [false]);

    d.restart().await;
    let paired = done(at_the_mac).await.0;
    assert!(paired.is_err(), "nobody is told it's paired: {paired:?}");
    assert_eq!(phones(&d), [false]);
    eventually("it comes back", async || phone.connect().await.ok()).await;
    assert_eq!(phones(&d), [true]);
    d.stop().await;
}

/// Neither a relay nor a pass is thought up, and no key is made.
#[tokio::test]
async fn without_a_relay_nothing_starts() {
    let mut d = Daemon::start([]).await;
    let (phone, mut phones) = unbounded_channel();
    let mut you = You {
        agrees: true,
        comes_back: true,
        digits: Arc::default(),
        phone,
        passes: Vec::new(),
    };
    let client = d.client().await;
    let why = pair(&client, None, &mut you).await.expect_err("no relay");
    assert_eq!(
        why.to_string(),
        "no relay yet; name one with pixelbots phone pair --relay <address>"
    );
    assert_eq!(you.passes, [""; 0]);
    assert!(phones.try_recv().is_err(), "no code was shown");
    assert!(!has_keys(&d));
    d.stop().await;
}
