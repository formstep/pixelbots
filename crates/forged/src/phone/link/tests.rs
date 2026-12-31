//! What the link refuses by itself, whatever the relay does about it: what
//! isn't a relay, and channels that may not go on. Every key, pass and folder
//! is made for its test.

use super::*;
use crate::phone::awake::LATE;
use crate::phone::paired::{Name, NewPhone, Paired};
use crate::phone::reads::{Reading, Reads};
use crate::phone::writes::Write;
use crate::platform::secrets::Store;
use crate::testing::config;
use forge_core::Clock;
use forge_phone::Channel;
use forge_phone::keys::{MacKey, Signs as _};
use forge_phone::relay::{Pass, PlaceKey};
use forge_proto::Request;
use forge_testkit::held_relay::{Held, HeldRelay, Sent};
use forge_testkit::relay::Relay;
use serde_json::json;
use std::pin::pin;
use std::sync::atomic::{AtomicI64, Ordering};
use std::task::{Context, Waker};
use tempfile::TempDir;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;
use tokio::time::sleep;

mod failed;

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
/// Another phone's, which isn't here.
const OTHER: Id = Hex([2; 16]);

/// The Mac's clock, which stands still but for what a test adds.
#[derive(Debug)]
struct Still(AtomicI64);

impl Clock for Still {
    fn now_ms(&self) -> i64 {
        1_800_000_000_000 + self.0.load(Ordering::SeqCst)
    }
}

/// A connection with nobody asking it for what comes next, so that a test
/// says what comes in; and the phone that's paired, by [`DOOR`].
struct Near {
    connection: Connection,
    clock: Arc<Still>,
    phone: Channel,
    _relay: Relay,
    _home: TempDir,
}

/// No read may reach it, but where a test wants what's broken.
struct Breaks;

impl Reads for Breaks {
    fn write(&self, _: u32, _: Write) -> Reading {
        unreachable!("no phone writes here")
    }

    fn answer(&self, _: u32, _: Request) -> Reading {
        Box::pin(async { panic!("made to break") })
    }
}

/// Answers every read with 5 MiB: more than 80 pieces.
struct Long;

impl Reads for Long {
    fn write(&self, _: u32, _: Write) -> Reading {
        unreachable!("no phone writes here")
    }

    fn answer(&self, _: u32, _: Request) -> Reading {
        Box::pin(async { Ok(json!("x".repeat(5 << 20)).into()) })
    }
}

impl Near {
    async fn new() -> Self {
        Self::reading(Arc::new(Breaks)).await
    }

    /// One whose phone gets a long answer while forged stops, by a relay
    /// that reads only when the test has it do so. Its task has asked for
    /// the last time whether it may go on.
    async fn leaving() -> (Self, Held) {
        let mut near = Self::reading(Arc::new(Long)).await;
        let relay = HeldRelay::start();
        let way = &near.connection.way;
        let at = relay.named();
        let (linked, held) = tokio::join!(
            MacLink::connect(&at, END, &way.pass, &way.keys.place),
            relay.opened()
        );
        (near.connection.link, near.connection.outbox) = linked.unwrap();
        near.connection.opened(1, DOOR).await;
        near.hears(HELLO).await;
        near.says(RUN_LIST).await;
        near.phone_takes().await;
        near.connection.shared.leaving.cancel();
        // One was in the queue. The next comes only by the last words, as
        // the task looks whether forged stops before it goes on sending.
        near.phone_takes().await;
        near.phone_takes().await;
        (near, held)
    }

    /// One where `reads` answers the phone's reads.
    async fn reading(reads: Arc<dyn Reads>) -> Self {
        let service = Service {
            within: Within::default(),
            late: LATE,
            reads,
        };
        let home = tempfile::tempdir().unwrap();
        let pass = Pass(Hex([0xa1; 32]));
        let relay = Relay::start(&[pass]).await;
        let keys = super::super::keys::Keys {
            mac: MacKey::generate().unwrap(),
            place: PlaceKey::generate().unwrap(),
        };
        let its_key = MacKey::generate().unwrap();
        let mut paired = Paired::open(home.path()).unwrap();
        let now = "2026-12-24T10:20:00Z".parse().unwrap();
        let other = MacKey::generate().unwrap();
        for (door, key) in [(DOOR, &its_key), (OTHER, &other)] {
            let new = NewPhone {
                name: Name::claimed("iPhone 15"),
                key: key.public_key(),
                answer_key: None,
                door,
            };
            let number = paired.add(&relay.named(), new, now).unwrap();
            paired.saw(number, now).unwrap();
        }
        let state = State::new(paired, "studio".into());
        let way = Way {
            relay: relay.named(),
            pass,
            keys,
        };
        let linked = MacLink::connect(&way.relay, END, &way.pass, &way.keys.place).await;
        let mac = way.keys.mac.public_key().hash();
        let store = Store::files(home.path());
        let clock = Arc::new(Still(AtomicI64::new(0)));
        let its_clock = Arc::clone(&clock) as Arc<dyn Clock>;
        let shared = Arc::new(Shared::new(state, store, its_clock));
        let daemon = Daemon::start(config(home.path())).await.unwrap();
        let connection = Connection::new(way, linked.unwrap(), shared, daemon, service);
        Self {
            connection,
            clock,
            phone: Channel::phone(mac, Arc::new(its_key)).unwrap(),
            _relay: relay,
            _home: home,
        }
    }

    /// Bring over what the phone has to send, on channel 1.
    async fn phone_sends(&mut self) {
        while let Some(piece) = self.phone.to_send() {
            self.connection.piece(1, piece).await;
        }
    }

    /// Bring over the next piece for it.
    async fn phone_takes(&mut self) {
        let next = timeout(SOON, self.connection.queue.recv()).await;
        match next.expect("something for the phone") {
            Some(Out::Piece(1, piece)) => self.phone.received(&piece).unwrap(),
            out => panic!("not for the phone: {out:?}"),
        }
    }

    /// The phone says `line` once it's in.
    async fn says(&mut self, line: &str) {
        self.phone_sends().await;
        while !self.phone.is_open() {
            self.phone_takes().await;
            self.phone_sends().await;
        }
        self.phone.send_line(line).unwrap();
        self.phone_sends().await;
    }

    /// The phone says `line` once it's in, and hears what it's answered.
    async fn hears(&mut self, line: &str) -> String {
        self.says(line).await;
        loop {
            if let Some(said) = self.phone.next_line().unwrap() {
                return said;
            }
            self.phone_takes().await;
        }
    }

    fn channels(&self) -> Vec<u32> {
        self.connection.channels.numbers()
    }

    /// The channels the relay is told to close: by the link, or else by the
    /// first task that ends by itself.
    async fn closes(&mut self) -> Vec<u32> {
        let mut queued = Vec::new();
        while self.connection.out.is_empty() {
            let Connection {
                queue, channels, ..
            } = &mut self.connection;
            let next = async {
                tokio::select! {
                    biased;
                    Some(out) = queue.recv() => Err(out),
                    over = channels.ended() => Ok(over),
                }
            };
            match timeout(SOON, next).await.expect("a task ends") {
                Err(out) => queued.push(out),
                Ok(over) => {
                    self.connection.over(&over).await;
                    break;
                }
            }
        }
        let out = self.connection.out.iter().cloned().map(Out::Say);
        let closes = out.chain(queued).filter_map(|out| match out {
            Out::Say(FromMac::Close { ch }) => Some(ch),
            _ => None,
        });
        closes.collect()
    }
}

/// For what comes at once: a test that waits longer hangs.
const SOON: Duration = Duration::from_secs(20);

#[tokio::test]
async fn a_door_that_isnt_open_gets_no_channel() {
    let mut near = Near::new().await;
    near.connection.opened(1, Hex([9; 16])).await;
    assert_eq!(near.channels(), [0; 0]);
    assert_eq!(near.closes().await, [1]);
}

/// Also when the relay says nothing of the older one's end.
#[tokio::test]
async fn a_door_has_one_channel_the_newer() {
    let mut near = Near::new().await;
    near.connection.opened(1, DOOR).await;
    near.connection.opened(2, DOOR).await;
    assert_eq!(near.channels(), [2]);
    assert_eq!(near.closes().await, [1]);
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
    let hello = hello.to_string();
    // A line the first channel still had to say comes after the next is in.
    let before = near.connection.channels.own(1);
    near.connection.opened(1, secret.door()).await;
    let its_key = MacKey::generate().unwrap().public_key();
    let line = hello.clone();
    let late = move |state: &mut State, now| state.line(before, &line, its_key, now);
    shared.with(late).await;
    assert!(matches!(asks().await, Ok(Err(_))), "taken for the next's");

    let key = Arc::new(MacKey::generate().unwrap());
    let mac = near.connection.way.keys.mac.public_key().hash();
    let paired = std::mem::replace(&mut near.phone, Channel::phone(mac, key).unwrap());
    near.says(&hello).await;
    let progress = asks().await.expect("it's open");
    if let Err(progress) = progress {
        let went_on = timeout(SOON, crate::phone::went_on(progress)).await;
        went_on.expect("it asks").unwrap();
    }
    assert!(matches!(asks().await, Ok(Ok(_))), "it asks");

    near.phone = paired;
    near.connection.opened(1, DOOR).await;
    assert!(asks().await.is_err(), "the pairing goes on");
    assert_eq!(near.channels(), [1]);
}

/// Nothing else happens then: no phone, no ring, and no ping is due yet.
#[tokio::test]
async fn a_timer_that_comes_late_by_the_clock_ends_the_connection() {
    let Near {
        connection,
        clock,
        _relay,
        _home,
        ..
    } = Near::new().await;
    tokio::time::pause();
    let wakes = async {
        sleep(Duration::from_secs(1)).await;
        clock.0.fetch_add(3_600_000, Ordering::SeqCst);
    };
    let ended = timeout(Duration::from_secs(10), connection.run());
    let (ended, ()) = tokio::join!(ended, wakes);
    let Ok(Ended::Slept(slept)) = ended else {
        panic!("it goes on");
    };
    assert!(slept > Duration::from_secs(3590), "{slept:?}");
}

/// After sleep at once, whatever failed before; and what another Mac or a
/// busy relay has forged wait goes by the clock, so sleep counts too.
#[tokio::test(start_paused = true)]
async fn after_sleep_it_connects_at_once_unless_it_has_to_wait() {
    let now = Instant::now();
    let after = |again: &Again| again.at.duration_since(now).as_secs();
    let mut again = Again::default();
    for _ in 0..9 {
        again.failed(Some(&LinkError::Lost));
    }
    assert!(after(&again) >= 48);
    again.woke(Duration::from_secs(11));
    assert_eq!(after(&again), 0);
    // And then as after any other loss.
    again.failed(Some(&LinkError::Lost));
    assert!(after(&again) <= 1);

    let replaced = LinkError::Closed(Why::Replaced);
    for (slept, waits) in [(11, 19), (29, 1), (30, 0), (3600, 0)] {
        let mut again = Again::default();
        again.lost(&replaced, Duration::ZERO);
        assert_eq!(after(&again), 30);
        again.woke(Duration::from_secs(slept));
        assert_eq!(after(&again), waits, "{slept}");
    }
}

/// A removal is told on a connection that may be dead already.
#[tokio::test]
async fn the_relay_has_heard_of_a_removal_once_a_later_ping_got_its_pong() {
    let mut near = Near::new().await;
    let shared = Arc::clone(&near.connection.shared);
    let remove = |state: &mut State, now| {
        state.connected(now);
        state.told(&[DOOR, OTHER], now);
        state.remove(1, oneshot::channel().0, now).unwrap();
    };
    shared.with(remove).await;
    let unfinished = async || {
        let look = |state: &mut State, now| {
            state.lost(&LinkError::Silent, now);
            state.unfinished().len()
        };
        shared.with(look).await
    };
    let doors = FromMac::Doors { doors: vec![OTHER] };
    near.connection.said(FromMac::Close { ch: 7 }).await;
    near.connection.said(doors).await;
    assert_eq!(unfinished().await, 1, "it was taken, and may be lost");
    near.connection.heard(1).await;
    assert_eq!(unfinished().await, 1, "only the close was heard");
    near.connection.heard(2).await;
    assert_eq!(unfinished().await, 0);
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
    let http = b"GET / HTTP/1.1\r\n\r\n".to_vec();
    near.connection.piece(1, http).await;
    assert_eq!(near.closes().await, [1]);
    assert_eq!(near.channels(), [0; 0]);
}

/// A bug in one phone's call: the others are served on.
#[tokio::test]
async fn a_task_that_breaks_off_ends_its_channel_alone() {
    let mut near = Near::new().await;
    near.connection.opened(1, DOOR).await;
    near.hears(HELLO).await;
    near.says(RUN_LIST).await;
    assert_eq!(near.closes().await, [1]);
    assert_eq!(near.channels(), [0; 0]);
}

/// The Mac still answers you while its phones are left.
#[tokio::test]
async fn a_phone_removed_while_forged_says_goodbye_gets_no_more_of_its_answer() {
    let (near, held) = Near::leaving().await;
    let sent = tokio::spawn(held.all());
    let mut connection = near.connection;
    let shared = Arc::clone(&connection.shared);
    let left = {
        let mut goodbye = pin!(connection.goodbye());
        let mut cx = Context::from_waker(Waker::noop());
        assert!(goodbye.as_mut().poll(&mut cx).is_pending(), "it began");
        let remove = |state: &mut State, now| state.remove(1, oneshot::channel().0, now);
        shared.with(remove).await.unwrap();
        timeout(SOON, goodbye).await
    };
    left.expect("nobody is left to wait for").unwrap();
    assert_eq!(connection.channels.numbers(), [0; 0]);
    connection.link.close().await;
    let sent = timeout(SOON, sent).await.unwrap().unwrap();
    let doors = FromMac::Doors { doors: vec![OTHER] };
    assert!(sent.contains(&Sent::Say(doors)), "{sent:?}");
    let pieces = sent.iter().filter(|sent| matches!(sent, Sent::Piece(..)));
    // One before the removal, and one that was in the queue.
    assert!(pieces.count() <= 2, "{sent:?}");
}

/// The connection is open, and nothing gets through it any more.
#[tokio::test]
async fn phones_are_left_after_2_seconds_if_the_relay_stops_reading() {
    let (near, _held) = Near::leaving().await;
    tokio::time::pause();
    let began = Instant::now();
    let ended = timeout(Duration::from_secs(60), near.connection.run()).await;
    let ended = ended.expect("it waits for the relay");
    assert!(matches!(ended, Ended::Leaving));
    let took = began.elapsed();
    assert!(took >= GOODBYE_WITHIN, "it didn't have to wait: {took:?}");
    assert!(took < crate::phone::LEFT_WITHIN, "{took:?}");
}

const RUN_LIST: &str = r#"{"jsonrpc":"2.0","id":2,"method":"run.list"}"#;

const HELLO: &str = r#"{"jsonrpc":"2.0","id":1,"method":"session.hello","params":{"client":"forge-ios/test","phone":1}}"#;

/// It asks on and on, and never takes an answer.
#[tokio::test]
async fn a_phone_that_takes_no_answers_is_closed() {
    let mut near = Near::new().await;
    near.connection.opened(1, DOOR).await;
    let said = near.hears(HELLO).await;
    assert!(said.contains("studio"), "{said}");
    let long = json!({ "jsonrpc": "2.0", "id": 2, "method": "x".repeat(1 << 20) });
    let long = long.to_string();
    // One that takes them may ask as much.
    for _ in 0..20 {
        near.hears(&long).await;
    }
    for _ in 0..20 {
        near.phone.send_line(&long).unwrap();
        near.phone_sends().await;
    }
    assert_eq!(near.channels(), [0; 0]);
    assert_eq!(near.closes().await, [1]);
}
