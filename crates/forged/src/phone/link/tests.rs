//! What the link refuses by itself, whatever the relay does about it: what
//! isn't a relay, and channels that may not go on. Every key, pass and folder
//! is made for its test.

use super::*;
use crate::phone::paired::{Name, NewPhone, Paired};
use crate::platform::secrets::Store;
use crate::testing::config;
use forge_core::Clock;
use forge_phone::Channel;
use forge_phone::keys::{MacKey, Signs as _};
use forge_phone::relay::{Pass, PlaceKey};
use forge_testkit::relay::Relay;
use serde_json::json;
use tempfile::TempDir;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;
use tokio::time::timeout;

// ------------------------------------------------------- what's no relay

/// What forged makes of a server that gives `answer`, and then keeps the
/// connection open.
async fn asked(answer: Option<String>) -> Result<(), String> {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let relay = listener.local_addr().unwrap().to_string().parse().unwrap();
    let serve = async {
        let (mut stream, _): (TcpStream, _) = listener.accept().await.unwrap();
        if let Some(answer) = answer {
            let asked = stream.read(&mut [0; 4096]).await.unwrap();
            assert_ne!(asked, 0, "it asks something");
            stream.write_all(answer.as_bytes()).await.unwrap();
        }
        std::future::pending::<()>().await;
        drop(stream);
    };
    let asked = async {
        let asked = timeout(Duration::from_secs(60), is_a_relay(&relay)).await;
        asked.expect("it gives up")
    };
    tokio::select! {
        said = asked => said.map_err(|why| why.to_string()),
        () = serve => unreachable!("it never ends"),
    }
}

fn answer(status: &str, length: usize, body: &str) -> String {
    let head = format!("HTTP/1.1 {status}\r\nContent-Length: {length}\r\n\r\n");
    head + body
}

#[tokio::test]
async fn only_what_says_that_its_a_relay_is_one() {
    let good = r#"{"relay":1}"#;
    let whole = |status, body: &str| answer(status, body.len(), body);
    asked(Some(whole("200 OK", good))).await.unwrap();
    // More than a relay says, and then nothing: it isn't waited for.
    let long = answer("200 OK", 1 << 30, &"x".repeat(2 * HEALTH_MOST));
    for (what, other) in [
        ("an error", whole("500 Internal Server Error", good)),
        ("no such page", whole("404 Not Found", good)),
        ("another number", whole("200 OK", r#"{"relay":2}"#)),
        ("no JSON", whole("200 OK", "hello")),
        ("too long", long),
    ] {
        let said = asked(Some(other)).await.expect_err(what);
        assert!(said.contains("doesn't answer as a relay"), "{said}");
        assert!(!said.contains("within 10 seconds"), "{what}: {said}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_relay_that_says_nothing_is_given_up() {
    let said = asked(None).await.unwrap_err();
    assert!(said.ends_with("no answer within 10 seconds"), "{said}");
}

// --------------------------------------------- channels that may not go on

const DOOR: Id = Hex([1; 16]);

#[derive(Debug)]
struct Still;

impl Clock for Still {
    fn now_ms(&self) -> i64 {
        1_800_000_000_000
    }
}

/// A connection with nobody asking it for what comes next, so that a test
/// says what comes in; and the phone that's paired, by [`DOOR`].
struct Near {
    connection: Connection,
    phone: Channel,
    _relay: Relay,
    _home: TempDir,
}

impl Near {
    async fn new() -> Self {
        let home = tempfile::tempdir().unwrap();
        let pass = Pass(Hex([0xa1; 32]));
        let relay = Relay::start(&[pass]).await;
        let keys = super::super::keys::Keys {
            mac: MacKey::generate().unwrap(),
            place: PlaceKey::generate().unwrap(),
        };
        let its_key = MacKey::generate().unwrap();
        let new = NewPhone {
            name: Name::claimed("iPhone 15"),
            key: its_key.public_key(),
            answer_key: None,
            door: DOOR,
        };
        let mut paired = Paired::open(home.path()).unwrap();
        let now = "2026-12-24T10:20:00Z".parse().unwrap();
        paired.add(&relay.named(), new, now).unwrap();
        paired.saw(1, now).unwrap();
        let state = State::new(paired, "studio".into());
        let way = Way {
            relay: relay.named(),
            pass,
            keys,
        };
        let linked = MacLink::connect(&way.relay, END, &way.pass, &way.keys.place).await;
        let mac = way.keys.mac.public_key().hash();
        let store = Store::files(home.path());
        let shared = Arc::new(Shared::new(state, store, Arc::new(Still)));
        let daemon = Daemon::start(config(home.path())).await.unwrap();
        let within = Within::default();
        let connection = Connection::new(way, linked.unwrap(), shared, daemon, within);
        Self {
            connection,
            phone: Channel::phone(mac, Arc::new(its_key)).unwrap(),
            _relay: relay,
            _home: home,
        }
    }

    /// Bring over what the phone has to send, on channel 1.
    async fn phone_sends(&mut self) {
        while let Some(piece) = self.phone.to_send() {
            self.connection.piece(1, &piece).await;
        }
    }

    /// The phone says `line` once it's in.
    async fn says(&mut self, line: &str) {
        while !self.phone.is_open() {
            self.phone_sends().await;
            while let Some(Out::Piece(1, piece)) = self.connection.next_out() {
                self.phone.received(&piece).unwrap();
            }
        }
        self.phone.send_line(line).unwrap();
        self.phone_sends().await;
    }

    /// The phone says `line` once it's in, and hears what it's answered.
    async fn hears(&mut self, line: &str) -> String {
        loop {
            self.phone_sends().await;
            while let Some(Out::Piece(1, piece)) = self.connection.next_out() {
                self.phone.received(&piece).unwrap();
            }
            if let Some(said) = self.phone.next_line().unwrap() {
                return said;
            }
            if self.phone.is_open() {
                self.phone.send_line(line).unwrap();
            }
        }
    }

    fn channels(&self) -> Vec<u32> {
        self.connection.served.keys().copied().collect()
    }

    /// The channels the relay is told to close.
    fn closes(&self) -> Vec<u32> {
        let out = self.connection.out.iter();
        out.filter_map(|out| match out {
            Out::Say(FromMac::Close { ch }) => Some(*ch),
            _ => None,
        })
        .collect()
    }
}

#[tokio::test]
async fn a_door_that_isnt_open_gets_no_channel() {
    let mut near = Near::new().await;
    near.connection.opened(1, Hex([9; 16])).await;
    assert_eq!(near.channels(), [0; 0]);
    assert_eq!(near.closes(), [1]);
}

/// Also when the relay says nothing of the older one's end.
#[tokio::test]
async fn a_door_has_one_channel_the_newer() {
    let mut near = Near::new().await;
    near.connection.opened(1, DOOR).await;
    near.connection.opened(2, DOOR).await;
    assert_eq!(near.channels(), [2]);
    assert_eq!(near.closes(), [1]);
}

/// Only a relay that breaks its own numbering does that. The pairing's answer
/// has a door in it, and would go to whoever has the number now.
#[tokio::test]
async fn a_number_given_out_again_ends_the_channel_that_had_it() {
    let mut near = Near::new().await;
    let (done, begun) = oneshot::channel();
    let start = Start {
        relay: near.connection.way.relay.clone(),
        typed: None,
        done,
    };
    let way = near.connection.way.clone();
    let shared = Arc::clone(&near.connection.shared);
    let open = move |state: &mut State, now| state.begin(start, way, now);
    shared.with(open).await;
    let begun = begun.await.unwrap().expect("it's open");
    let asks = async || {
        shared
            .with(move |state, now| state.asks(begun.id, now))
            .await
    };

    let secret = begun.code.secret;
    near.connection.opened(1, secret.door()).await;
    let hello = json!({ "jsonrpc": "2.0", "id": 1, "method": "session.hello", "params": {
        "client": "forge-ios/test", "phone": 1,
        "pair": { "secret": secret.to_hex().to_string(), "name": "iPad" } } });
    let key = Arc::new(MacKey::generate().unwrap());
    let mac = near.connection.way.keys.mac.public_key().hash();
    let paired = std::mem::replace(&mut near.phone, Channel::phone(mac, key).unwrap());
    near.says(&hello.to_string()).await;
    assert!(matches!(asks().await, Ok(Ok(_))), "it asks");

    near.phone = paired;
    near.connection.opened(1, DOOR).await;
    assert!(asks().await.is_err(), "the pairing goes on");
    assert_eq!(near.channels(), [1]);
}

/// The relay closes its socket too, but isn't relied on for it.
#[tokio::test]
async fn a_channel_isnt_served_once_its_door_is_closed() {
    let mut near = Near::new().await;
    near.connection.opened(1, DOOR).await;
    let look = |doors| Look {
        doors,
        answers: Vec::new(),
        paired: Vec::new(),
        starts: false,
        is_ready: false,
        is_looked_up: false,
        until: None,
    };
    near.connection.heed(look(vec![DOOR])).await;
    assert_eq!(near.channels(), [1]);
    near.connection.heed(look(Vec::new())).await;
    assert_eq!(near.channels(), [0; 0]);
}

#[tokio::test]
async fn a_channel_that_speaks_no_tls_is_closed() {
    let mut near = Near::new().await;
    near.connection.opened(1, DOOR).await;
    near.connection.piece(1, b"GET / HTTP/1.1\r\n\r\n").await;
    assert_eq!(near.channels(), [0; 0]);
    assert_eq!(near.closes(), [1]);
}

/// It asks on and on, and never takes an answer.
#[tokio::test]
async fn a_phone_that_takes_no_answers_is_closed() {
    let mut near = Near::new().await;
    near.connection.opened(1, DOOR).await;
    let hello = json!({ "jsonrpc": "2.0", "id": 1, "method": "session.hello",
        "params": { "client": "forge-ios/test", "phone": 1 } });
    let said = near.hears(&hello.to_string()).await;
    assert!(said.contains("studio"), "{said}");
    let long = json!({ "jsonrpc": "2.0", "id": 2, "method": "x".repeat(1 << 20) });
    let long = long.to_string();
    for _ in 0..20 {
        near.phone.send_line(&long).unwrap();
        near.phone_sends().await;
    }
    assert_eq!(near.channels(), [0; 0]);
    assert_eq!(near.closes(), [1]);
}
