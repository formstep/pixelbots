//! The channels' tasks with nobody but the test to take what they have for
//! the relay. Every key and folder is made for its test.
//!
//! The runtime's clock stands still: it moves on only when nobody has
//! anything left to do, and then to the next thing that's waited for.

use super::*;
use crate::phone::paired::{Name, NewPhone, Paired};
use crate::phone::serving::{Reading, Within};
use crate::phone::state::State;
use crate::platform::secrets::Store;
use forge_core::Clock;
use forge_phone::Channel;
use forge_phone::keys::{MacKey, Signs as _};
use forge_phone::relay::Hex;
use forge_proto::Request;
use serde_json::{Value, json};
use std::time::Duration;
use tempfile::TempDir;
use tokio::sync::Semaphore;
use tokio::time::{Instant, sleep, timeout};

#[derive(Debug)]
struct Still;

impl Clock for Still {
    fn now_ms(&self) -> i64 {
        1_800_000_000_000
    }
}

/// Answers `run.list` once it may, `card.show` with 4 MiB, and any other read
/// at once.
struct Slow(Arc<Semaphore>);

impl Reads for Slow {
    fn answer(&self, _: u32, req: Request) -> Reading {
        let may = Arc::clone(&self.0);
        Box::pin(async move {
            Ok(match req.method.as_str() {
                "run.list" => {
                    may.acquire().await.unwrap().forget();
                    json!("slow")
                }
                "card.show" => json!("x".repeat(4 << 20)),
                _ => json!("quick"),
            })
        })
    }
}

struct Mac {
    channels: Channels,
    queue: mpsc::Receiver<Out>,
    shared: Arc<Shared>,
    /// Lets one slow read be answered with each permit.
    may: Arc<Semaphore>,
    /// Phone 1 is on channel 1, and so on.
    phones: Vec<Channel>,
    /// Theirs, in that order, and the Mac's.
    keys: Vec<Arc<MacKey>>,
    key: MacKey,
    _home: TempDir,
}

fn hello() -> Value {
    json!({ "client": "forge-ios/test", "phone": 1 })
}

impl Mac {
    /// With two phones that said hello.
    async fn new() -> Self {
        let home = tempfile::tempdir().unwrap();
        let key = MacKey::generate().unwrap();
        let mut paired = Paired::open(home.path()).unwrap();
        let (relay, now) = ("relay.example", "2026-12-24T10:20:00Z");
        let (relay, now) = (relay.parse().unwrap(), now.parse().unwrap());
        let (mut phones, mut keys) = (Vec::new(), Vec::new());
        for door in [1, 2] {
            let its_key = Arc::new(MacKey::generate().unwrap());
            let new = NewPhone {
                name: Name::claimed("iPhone 15"),
                key: its_key.public_key(),
                answer_key: None,
                door: Hex([door; 16]),
            };
            let number = paired.add(&relay, new, now).unwrap();
            paired.saw(number, now).unwrap();
            let hash = key.public_key().hash();
            phones.push(Channel::phone(hash, Arc::clone(&its_key) as _).unwrap());
            keys.push(its_key);
        }
        let state = State::new(paired, "studio".into());
        let shared = Shared::new(state, Store::files(home.path()), Arc::new(Still));
        let shared = Arc::new(shared);
        let may = Arc::new(Semaphore::new(0));
        let reads = Arc::new(Slow(Arc::clone(&may)));
        let (channels, queue) = Channels::new(Arc::clone(&shared), reads);
        let mut mac = Self {
            channels,
            queue,
            shared,
            may,
            phones,
            keys,
            key,
            _home: home,
        };
        for ch in [1, 2] {
            mac.opens(ch, ch).await;
            mac.asks(ch, 1, "session.hello", &hello());
            assert_eq!(mac.hears(ch).await["result"]["mac"], "studio");
        }
        mac
    }

    /// Phone `ch` comes in by its door, and says nothing yet.
    async fn opens(&mut self, ch: u32, own: u32) {
        let door = Hex([u8::try_from(ch).unwrap(); 16]);
        let opened = move |state: &mut State, now| state.opened(own, door, now);
        let who = self.shared.with(opened).await.expect("its door is open");
        let now = Instant::now();
        let served = Served::new(&self.key, door, who, Within::default(), now).unwrap();
        self.channels.serve(ch, own, served);
        while !self.phone(ch).is_open() {
            self.sends(ch);
            self.takes().await;
        }
        self.sends(ch);
    }

    /// Phone `ch` leaves, and is there again on a new channel.
    async fn comes_again(&mut self, ch: u32, own: u32) {
        self.channels.end(ch).await;
        let key = Arc::clone(&self.keys[ch as usize - 1]);
        let hash = self.key.public_key().hash();
        *self.phone(ch) = Channel::phone(hash, key).unwrap();
        self.opens(ch, own).await;
    }

    fn phone(&mut self, ch: u32) -> &mut Channel {
        &mut self.phones[ch as usize - 1]
    }

    fn sends(&mut self, ch: u32) {
        while let Some(piece) = self.phone(ch).to_send() {
            self.channels.piece(ch, piece).unwrap();
        }
    }

    fn asks(&mut self, ch: u32, id: u64, method: &str, params: &Value) {
        self.says(ch, id, method, params);
        self.sends(ch);
    }

    /// Phone `ch` has a request to send, which isn't brought over yet.
    fn says(&mut self, ch: u32, id: u64, method: &str, params: &Value) {
        let line = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        self.phone(ch).send_line(&line.to_string()).unwrap();
    }

    /// Bring over the next piece there is, and say whose it was.
    async fn takes(&mut self) -> u32 {
        match self.queue.recv().await.expect("there are channels") {
            Out::Piece(ch, piece) => {
                self.phone(ch).received(&piece).unwrap();
                ch
            }
            Out::Say(what) => panic!("it's said to the relay: {what:?}"),
        }
    }

    /// The next answer phone `ch` gets.
    async fn hears(&mut self, ch: u32) -> Value {
        loop {
            if let Some(line) = self.phone(ch).next_line().unwrap() {
                return serde_json::from_str(&line).unwrap();
            }
            self.takes().await;
        }
    }

    /// Wait until nobody has anything left to do.
    async fn settled(&self) {
        sleep(Duration::from_millis(1)).await;
    }

    async fn removed(&self, number: u32) {
        let remove = move |state: &mut State, now| state.removed_now(number, now);
        self.shared.with(remove).await;
    }
}

const CLOSE: Out = Out::Say(FromMac::Close { ch: 1 });

#[tokio::test(start_paused = true)]
async fn a_long_answer_doesnt_hold_up_another_phones_short_one() {
    let mut mac = Mac::new().await;
    mac.asks(1, 2, "card.show", &json!({}));
    assert_eq!(mac.takes().await, 1, "the long one is on its way");
    mac.asks(2, 2, "bot.list", &json!({}));
    mac.settled().await;
    // One piece is in the queue, and one was waiting to be.
    let turns = [mac.takes().await, mac.takes().await, mac.takes().await];
    assert_eq!(turns, [1, 1, 2]);
    let said = mac.phone(2).next_line().unwrap().expect("its answer");
    assert!(said.contains("quick"), "{said}");
    let long = mac.hears(1).await;
    assert_eq!(long["result"].as_str().map(str::len), Some(4 << 20));
}

#[tokio::test(start_paused = true)]
async fn a_slow_call_holds_up_its_own_phone_alone() {
    let mut mac = Mac::new().await;
    mac.asks(1, 2, "run.list", &json!({}));
    mac.asks(1, 3, "bot.list", &json!({}));
    mac.asks(2, 2, "bot.list", &json!({}));
    assert_eq!(mac.hears(2).await["id"], 2);
    mac.settled().await;
    mac.queue.try_recv().unwrap_err();
    // And its own answers come as it asked.
    mac.may.add_permits(1);
    assert_eq!(mac.hears(1).await["id"], 2);
    assert_eq!(mac.hears(1).await["id"], 3);
}

/// The link may not have heard yet that it's removed.
#[tokio::test(start_paused = true)]
async fn a_phone_removed_during_its_call_gets_no_answer() {
    let mut mac = Mac::new().await;
    mac.asks(1, 2, "run.list", &json!({}));
    mac.settled().await;
    mac.removed(1).await;
    mac.may.add_permits(1);
    assert_eq!(mac.queue.recv().await, Some(CLOSE));
    assert_eq!(mac.channels.ended().await.ch, 1);
    mac.asks(2, 2, "bot.list", &json!({}));
    assert_eq!(mac.hears(2).await["id"], 2, "the other is served on");
}

/// Not even what the gate would refuse it.
#[tokio::test(start_paused = true)]
async fn a_removed_phones_next_line_isnt_read() {
    for method in ["bot.list", "no.method", "session.hello"] {
        let mut mac = Mac::new().await;
        mac.removed(1).await;
        let params = json!({ "client": "forge-ios/test", "phone": 1 });
        mac.asks(1, 2, method, &params);
        assert_eq!(mac.queue.recv().await, Some(CLOSE), "{method}");
    }
}

/// Its lines aren't read meanwhile, but that some come is seen.
#[tokio::test(start_paused = true)]
async fn a_phone_that_goes_silent_during_its_call_is_closed() {
    let mut mac = Mac::new().await;
    // It would be closed for its own silence.
    mac.channels.end(2).await;
    mac.asks(1, 2, "run.list", &json!({}));
    sleep(Duration::from_secs(59)).await;
    mac.asks(1, 3, "session.ping", &json!({}));
    sleep(Duration::from_secs(59)).await;
    mac.queue.try_recv().unwrap_err();
    let closed = timeout(Duration::from_secs(3), mac.queue.recv()).await;
    assert_eq!(closed.expect("it's silent for too long"), Some(CLOSE));
}

/// An answer may take longer to send than a phone may be silent. What it
/// said meanwhile counts, though it isn't read yet; what it had said before
/// doesn't.
#[tokio::test(start_paused = true)]
async fn a_phone_is_silent_only_if_nothing_came_while_its_answer_was_sent() {
    for pings in [true, false] {
        let mut mac = Mac::new().await;
        // It would be closed for its own silence.
        mac.channels.end(2).await;
        mac.asks(1, 2, "card.show", &json!({}));
        mac.asks(1, 3, "bot.list", &json!({}));
        for _ in 0..3 {
            sleep(Duration::from_secs(20)).await;
            if pings {
                mac.asks(1, 4, "session.ping", &json!({}));
            }
        }
        // 61 seconds in which nobody took anything for the relay.
        sleep(Duration::from_secs(1)).await;
        let long = mac.hears(1).await;
        assert_eq!(long["result"].as_str().map(str::len), Some(4 << 20));
        if pings {
            assert_eq!(mac.hears(1).await["id"], 3);
            assert_eq!(mac.hears(1).await["id"], 4);
        } else {
            assert_eq!(mac.queue.recv().await, Some(CLOSE));
        }
    }
}

/// Whatever else it sends: only the answered hello gives a phone more time.
#[tokio::test(start_paused = true)]
async fn a_hello_that_waits_unread_for_10_seconds_is_too_late() {
    for (seconds, in_one_piece) in [(9, false), (9, true), (11, false), (11, true)] {
        let is_late = seconds > 10;
        let mut mac = Mac::new().await;
        mac.comes_again(1, 3).await;
        // Phone 2's long answer fills the queue, so that what phone 1 is
        // refused can't go out.
        mac.asks(2, 2, "card.show", &json!({}));
        mac.settled().await;
        if in_one_piece {
            mac.says(1, 1, "run.list", &json!({}));
            mac.says(1, 2, "session.hello", &hello());
            let piece = mac.phone(1).to_send().expect("both lines");
            assert_eq!(mac.phone(1).to_send(), None, "they're one piece");
            mac.channels.piece(1, piece).unwrap();
        } else {
            mac.asks(1, 1, "run.list", &json!({}));
            mac.settled().await;
            mac.asks(1, 2, "session.hello", &hello());
        }
        sleep(Duration::from_secs(seconds)).await;
        let refused = mac.hears(1).await;
        assert!(refused["error"].is_object(), "{refused}");
        if is_late {
            loop {
                match mac.queue.recv().await.expect("it's closed") {
                    CLOSE => break,
                    Out::Piece(1, _) => panic!("it was let in after all"),
                    _ => {}
                }
            }
        } else {
            assert_eq!(mac.hears(1).await["result"]["mac"], "studio");
        }
    }
}

/// Once it's ended, nothing more of a channel comes, and its call is given
/// up.
#[tokio::test(start_paused = true)]
async fn a_channel_thats_ended_leaves_no_task() {
    let mut mac = Mac::new().await;
    let idle = Arc::strong_count(&mac.may);
    for ch in [1, 2] {
        mac.asks(ch, 2, "run.list", &json!({}));
    }
    mac.settled().await;
    assert_eq!(Arc::strong_count(&mac.may), idle + 2);
    mac.channels.end(1).await;
    assert_eq!(Arc::strong_count(&mac.may), idle + 1);
    assert_eq!(mac.channels.numbers(), [2]);
    mac.channels.end_all().await;
    assert_eq!(Arc::strong_count(&mac.may), idle);
    mac.queue.try_recv().unwrap_err();
}

/// A phone that sends on and on while its call is worked on.
#[tokio::test(start_paused = true)]
async fn only_so_much_waits_for_a_task() {
    let mut mac = Mac::new().await;
    mac.asks(1, 2, "run.list", &json!({}));
    mac.settled().await;
    for _ in 0..WAITING {
        mac.channels.piece(1, vec![0]).unwrap();
    }
    assert_eq!(mac.channels.piece(1, vec![0]), Err(TooMuch));
    assert_eq!(mac.channels.piece(2, vec![0]), Ok(()));
}
