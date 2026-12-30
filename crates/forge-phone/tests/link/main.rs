//! Both ends of a connection over sockets: through `forge_testkit::relay`,
//! and against a relay that doesn't behave as one.

mod no_relay;

use forge_phone::keys::{MacKey, Signs};
use forge_phone::link::{FromRelay, LinkError, MacLink, PhoneLink, Way};
use forge_phone::pairing::PairingSecret;
use forge_phone::relay::{
    FromMac, HANDSHAKE_WITHIN, Hex, PING_EVERY, PONG_WITHIN, Pass, PlaceKey, Refusal, ToMac, Why,
};
use forge_phone::{Error, LINE, Peer};
use forge_testkit::fake_mac::{FakeMac, Seen};
use forge_testkit::relay::Relay;
use no_relay::NoRelay;
use std::sync::Arc;
use std::task::{Context, Waker};
use std::time::Duration;
use tokio::time::Instant;
use tokio_tungstenite::tungstenite::Message;

const PASS: Pass = Pass(Hex([0xa5; 32]));
const PLACE: PlaceKey = PlaceKey(Hex([7; 32]));
const DOOR: Hex<16> = Hex([1; 16]);
const END: &str = "forge-ios/test";

fn key() -> MacKey {
    MacKey::generate().expect("a key")
}

async fn mac(relay: &Relay) -> FakeMac {
    let mac = FakeMac::open(&relay.named(), &PASS, &PLACE, key()).await;
    mac.expect("the relay takes it")
}

/// A Mac's link to what isn't a relay, and the other side of it.
async fn mac_link(server: &NoRelay) -> (MacLink, no_relay::Socket) {
    let here = server.here();
    let (connected, socket) = tokio::join!(
        MacLink::connect(&here, "forged/test", &PASS, &PLACE),
        server.opened()
    );
    (connected.expect("an upgrade").0, socket)
}

/// The way in by `door`, as a paired phone keeps it.
fn way(mac: &FakeMac, door: Hex<16>) -> Way {
    let code = mac.code(PairingSecret::new([0; 16]));
    Way {
        relay: code.relay,
        place: code.place,
        door,
        mac: code.mac,
    }
}

async fn phone(way: &Way, key: &MacKey) -> Result<PhoneLink, LinkError> {
    PhoneLink::connect(way, END, Arc::new(key.clone())).await
}

/// A Mac with one phone let in, which has said "hello".
async fn both(relay: &Relay) -> (FakeMac, PhoneLink) {
    let mut mac = mac(relay).await;
    let phone_key = key();
    let peer = Peer::Paired(phone_key.public_key());
    mac.doors(&[(DOOR, peer)]).await;
    let way = way(&mac, DOOR);
    let phone = came(&mut mac, phone(&way, &phone_key)).await;
    let mut phone = phone.expect("it's let in");
    phone.send_line("hello").expect("it's open");
    let heard = while_phone(&mut phone, mac.next_line()).await;
    assert_eq!(heard, (1, "hello".to_string()));
    (mac, phone)
}

/// A phone that connects, while the Mac serves it.
async fn came(
    mac: &mut FakeMac,
    phone: impl Future<Output = Result<PhoneLink, LinkError>>,
) -> Result<PhoneLink, LinkError> {
    // Its doors are said before it's asked for what comes next.
    let mut phone = std::pin::pin!(phone);
    loop {
        tokio::select! {
            came = &mut phone => return came,
            seen = mac.next() => match seen.expect("the relay is there") {
                // If the Mac refuses it, the phone hears that next.
                Seen::Came(..) | Seen::Ended(..) | Seen::Cut(_) => {}
                Seen::Line(ch, line) => panic!("{ch} said {line}"),
            },
        }
    }
}

/// What `mac` gives, while the phone goes on. It may hear nothing yet.
async fn while_phone<T>(phone: &mut PhoneLink, mac: impl Future<Output = T>) -> T {
    tokio::select! {
        got = mac => got,
        line = phone.next_line() => panic!("the phone got {line:?}"),
    }
}

/// What the phone hears next, while the Mac goes on.
async fn next_line(phone: &mut PhoneLink, mac: &mut FakeMac) -> Result<String, LinkError> {
    let mut line = std::pin::pin!(phone.next_line());
    loop {
        tokio::select! {
            line = &mut line => return line,
            _ = mac.next() => {}
        }
    }
}

#[tokio::test]
async fn a_phone_and_its_mac_exchange_lines_through_a_relay() {
    let relay = Relay::start(&[PASS]).await;
    let (mut mac, mut phone) = both(&relay).await;
    mac.send(1, "good morning");
    let heard = next_line(&mut phone, &mut mac).await;
    assert_eq!(heard, Ok("good morning".to_string()));
    assert!(mac.phone(1).peer().is_some());
}

/// Asked again and again, as beside a timer in a `select!`, an end neither
/// loses bytes nor sends them twice.
#[tokio::test]
async fn the_longest_lines_go_both_ways_at_once_and_asking_may_be_cut_short() {
    let relay = Relay::start(&[PASS]).await;
    let (mut mac, mut phone) = both(&relay).await;
    let (up, down) = ("u".repeat(LINE), "d".repeat(LINE));
    phone.send_line(&up).unwrap();
    mac.send(1, &down);
    let (mut from_phone, mut from_mac) = (None, None);
    while from_phone.is_none() || from_mac.is_none() {
        tokio::select! {
            line = phone.next_line() => from_mac = Some(line.unwrap()),
            seen = mac.next() => {
                if let Seen::Line(_, line) = seen.unwrap() {
                    from_phone = Some(line);
                }
            }
            () = tokio::time::sleep(Duration::from_millis(1)) => {}
        }
    }
    assert!(from_phone == Some(up), "the Mac got another line");
    assert!(from_mac == Some(down), "the phone got another line");
}

/// While the relay is slow, what a phone is owed waits with whoever can still
/// throw it away.
#[tokio::test]
async fn a_macs_link_takes_one_message_ahead() {
    let relay = Relay::start(&[PASS]).await;
    let connected = MacLink::connect(&relay.named(), "forged/test", &PASS, &PLACE).await;
    // Nobody asks the link what comes next, so nothing goes out.
    let (_link, outbox) = connected.unwrap();
    let mut cx = Context::from_waker(Waker::noop());
    let mut takes = || {
        std::pin::pin!(outbox.piece(1, b"one"))
            .poll(&mut cx)
            .is_ready()
    };
    assert!(takes());
    assert!(!takes(), "it took a second one");
}

#[tokio::test]
async fn a_relay_refuses_a_mac_without_a_pass_it_knows() {
    let relay = Relay::start(&[PASS]).await;
    let unknown = Pass(Hex([1; 32]));
    let refused = MacLink::connect(&relay.named(), "forged/test", &unknown, &PLACE).await;
    let refused = refused.map(drop);
    assert_eq!(refused, Err(LinkError::Refused(Refusal::Pass)));
}

#[tokio::test]
async fn a_phone_is_told_of_a_closed_door_and_of_no_mac() {
    let relay = Relay::start(&[PASS]).await;
    let mut mac = mac(&relay).await;
    mac.doors(&[(DOOR, Peer::Pairing)]).await;
    let other = way(&mac, Hex([2; 16]));
    let refused = came(&mut mac, phone(&other, &key())).await.map(drop);
    assert_eq!(refused, Err(LinkError::Closed(Why::Door)));

    let way = way(&mac, DOOR);
    mac.close().await;
    let refused = phone(&way, &key()).await.map(drop);
    assert_eq!(refused, Err(LinkError::Closed(Why::NoMac)));
}

/// A relay that puts itself between them has another key.
#[tokio::test]
async fn a_phone_leaves_a_mac_with_another_key() {
    let relay = Relay::start(&[PASS]).await;
    let mut mac = mac(&relay).await;
    mac.doors(&[(DOOR, Peer::Pairing)]).await;
    let way = Way {
        mac: key().public_key().hash(),
        ..way(&mac, DOOR)
    };
    let refused = came(&mut mac, phone(&way, &key())).await.map(drop);
    assert_eq!(refused, Err(LinkError::Channel(Error::WrongKey)));
}

#[tokio::test]
async fn a_mac_refuses_a_phone_that_has_the_door_and_not_the_key() {
    let relay = Relay::start(&[PASS]).await;
    let mut mac = mac(&relay).await;
    let peer = Peer::Paired(key().public_key());
    mac.doors(&[(DOOR, peer)]).await;
    let way = way(&mac, DOOR);
    let thief = key();
    let (heard, seen) = tokio::join!(
        async {
            // Its own end is open first; it learns what the Mac thinks next.
            let mut phone = phone(&way, &thief).await?;
            phone.send_line("let me in")?;
            phone.next_line().await
        },
        async {
            assert_eq!(mac.next().await, Ok(Seen::Came(1, DOOR)));
            let seen = mac.next().await;
            // Send the refusal, until the phone has left.
            while mac.next().await != Ok(Seen::Ended(1, Error::WrongKey)) {}
            seen
        }
    );
    assert_eq!(seen, Ok(Seen::Ended(1, Error::WrongKey)));
    let Err(LinkError::Channel(Error::Handshake(_))) = heard else {
        panic!("the phone got {heard:?}");
    };
}

#[tokio::test]
async fn a_clean_end_is_told_from_a_connection_that_was_cut() {
    let relay = Relay::start(&[PASS]).await;
    let (mut mac, mut phone) = both(&relay).await;
    mac.end(1);
    let ended = next_line(&mut phone, &mut mac).await;
    assert_eq!(ended, Err(LinkError::Channel(Error::Closed)));

    let (mut mac, mut phone) = both(&relay).await;
    mac.cut(1);
    let ended = next_line(&mut phone, &mut mac).await;
    assert_eq!(ended, Err(LinkError::Closed(Why::Closed)));

    let (mac, mut phone) = both(&relay).await;
    drop(relay);
    assert_eq!(phone.next_line().await, Err(LinkError::Lost));
    drop(mac);
}

#[tokio::test]
async fn a_mac_hears_whether_a_phone_left_or_was_cut() {
    let relay = Relay::start(&[PASS]).await;
    let (mut mac, phone) = both(&relay).await;
    let (seen, ()) = tokio::join!(mac.next(), phone.close());
    assert_eq!(seen, Ok(Seen::Ended(1, Error::Closed)));

    let (mut mac, phone) = both(&relay).await;
    drop(phone);
    assert_eq!(mac.next().await, Ok(Seen::Cut(1)));
}

#[tokio::test]
async fn a_newer_mac_takes_the_place() {
    let relay = Relay::start(&[PASS]).await;
    let (mut older, mut phone) = both(&relay).await;
    let _newer = mac(&relay).await;
    assert_eq!(older.next().await, Err(LinkError::Closed(Why::Replaced)));
    let ended = phone.next_line().await;
    assert_eq!(ended, Err(LinkError::Closed(Why::Again)));
}

/// 26 seconds after a ping that got its pong, nothing is wrong.
#[tokio::test]
async fn pongs_keep_a_silent_connection() {
    let relay = Relay::start(&[PASS]).await;
    let (mut mac, mut phone) = both(&relay).await;
    tokio::time::pause();
    // While a thread works, time stands still but for `advance`.
    let (done, wait) = std::sync::mpsc::channel::<()>();
    let working = tokio::task::spawn_blocking(move || wait.recv());
    for _ in 0..4 {
        tokio::time::advance(PING_EVERY + Duration::from_secs(1)).await;
        // The second line is behind the ping and its pong.
        for line in ["are you there?", "still?"] {
            phone.send_line(line).unwrap();
            let (ch, heard) = while_phone(&mut phone, mac.next_line()).await;
            assert_eq!(heard, line);
            mac.send(ch, "yes");
            let answer = next_line(&mut phone, &mut mac).await;
            assert_eq!(answer, Ok("yes".to_string()));
        }
    }
    drop(done);
    working.await.unwrap().unwrap_err();
}

/// That a message was taken says nothing: the relay may be long gone.
#[tokio::test]
async fn a_control_message_is_heard_once_a_later_ping_got_its_pong() {
    let relay = Relay::start(&[PASS]).await;
    let connected = MacLink::connect(&relay.named(), "forged/test", &PASS, &PLACE).await;
    let (mut mac, outbox) = connected.expect("the relay takes it");
    let doors = FromMac::Doors { doors: vec![DOOR] };
    outbox.say(&doors).await.unwrap();
    // The link takes the second once it's asked, and so sends the first.
    let (sent, heard) = tokio::join!(outbox.piece(9, b"no control message"), mac.next());
    sent.unwrap();
    let closed = FromRelay::Control(ToMac::Closed { ch: 9 });
    assert_eq!(heard, Ok(closed));
    tokio::time::pause();
    // While a thread works, time stands still but for `advance`.
    let (done, wait) = std::sync::mpsc::channel::<()>();
    let working = tokio::task::spawn_blocking(move || wait.recv());
    let ping_is_due = PING_EVERY + Duration::from_secs(1);
    tokio::time::advance(ping_is_due).await;
    let heard = {
        let mut next = std::pin::pin!(mac.next());
        let mut cx = Context::from_waker(Waker::noop());
        assert!(next.as_mut().poll(&mut cx).is_pending());
        // The ping is out, and this only behind it.
        outbox.say(&doors).await.unwrap();
        next.await
    };
    assert_eq!(heard, Ok(FromRelay::Heard(1)));
    tokio::time::advance(ping_is_due).await;
    assert_eq!(mac.next().await, Ok(FromRelay::Heard(2)));
    drop(done);
    working.await.unwrap().unwrap_err();
}

#[tokio::test]
async fn a_relay_that_answers_no_ping_is_given_up() {
    let server = NoRelay::start().await;
    let (mut mac, _socket) = mac_link(&server).await;
    tokio::time::pause();
    let before = Instant::now();
    let heard = tokio::time::timeout(PING_EVERY * 4, mac.next()).await;
    assert_eq!(heard, Ok(Err(LinkError::Silent)));
    let waited = before.elapsed().as_secs();
    assert_eq!(waited, (PING_EVERY + PONG_WITHIN).as_secs());
}

#[tokio::test]
async fn a_mac_that_shakes_no_hands_is_given_up() {
    let server = NoRelay::start().await;
    let way = server.way();
    let key = key();
    let (connected, waited) = tokio::join!(phone(&way, &key), async {
        let mut socket = server.opened().await;
        // Its first bytes are here, so all but the answer was waited for.
        assert!(matches!(socket.hears().await, Some(Message::Binary(_))));
        tokio::time::pause();
        let before = Instant::now();
        assert_eq!(socket.hears().await, None);
        before.elapsed()
    });
    assert_eq!(connected.map(drop), Err(LinkError::NoHandshake));
    assert!(waited.as_secs() <= HANDSHAKE_WITHIN.as_secs(), "{waited:?}");
}

#[tokio::test]
async fn refuses_what_no_relay_sends_a_phone() {
    for message in [
        Message::text("{}"),
        Message::binary(vec![0; 65_537]),
        Message::binary(vec![0; 10 << 20]),
    ] {
        let server = NoRelay::start().await;
        let way = server.way();
        let key = key();
        let (connected, _socket) = tokio::join!(phone(&way, &key), async {
            let mut socket = server.opened().await;
            socket.says(message).await;
            socket
        });
        assert_eq!(connected.map(drop), Err(LinkError::Nonsense));
    }
}

#[tokio::test]
async fn refuses_what_no_relay_sends_a_mac() {
    let long = format!(r#"{{"t":"closed","ch":1}}{}"#, " ".repeat(4096));
    for message in [
        Message::text("hello"),
        Message::text(r#"["closed",1]"#),
        Message::text(r#"{"t":"open","ch":1}"#),
        Message::text(r#"{"t":"open","ch":1,"door":"01"}"#),
        Message::text(long),
        Message::binary(vec![0; 3]),
        Message::binary(vec![0; 65_541]),
    ] {
        let server = NoRelay::start().await;
        let shown = message.to_string();
        let (mut mac, mut socket) = mac_link(&server).await;
        let (heard, ()) = tokio::join!(mac.next(), socket.says(message));
        assert_eq!(heard, Err(LinkError::Nonsense), "{shown}");
    }
}

#[tokio::test]
async fn refuses_an_address_where_no_relay_answers() {
    for (status, why) in [
        (200, LinkError::NoRelay(200)),
        // It follows nobody elsewhere.
        (302, LinkError::NoRelay(302)),
        (502, LinkError::NoRelay(502)),
        (429, LinkError::Refused(Refusal::SlowDown)),
    ] {
        let server = NoRelay::start().await;
        let way = server.way();
        let key = key();
        let (connected, _) = tokio::join!(phone(&way, &key), server.answers(status));
        assert_eq!(connected.map(drop), Err(why));
    }

    let server = NoRelay::start().await;
    let way = server.way();
    drop(server);
    let Err(LinkError::Unreachable(_)) = phone(&way, &key()).await else {
        panic!("nobody was there");
    };
}

/// They stand in `forge phone list`.
#[test]
fn what_a_person_can_do_something_about_is_said_in_words() {
    for (why, said) in [
        (
            LinkError::Refused(Refusal::Pass),
            "the relay refused the connection: it doesn't take this Mac's pass",
        ),
        (
            LinkError::Refused(Refusal::SlowDown),
            "the relay refused the connection: too many requests from this address",
        ),
        (
            LinkError::Closed(Why::Replaced),
            "the relay closed the connection: a newer one took its place",
        ),
        (
            LinkError::Closed(Why::TooMany),
            "the relay closed the connection: too many messages in a minute",
        ),
        (
            LinkError::Closed(Why::BadFrame),
            "the relay closed the connection: bad_frame",
        ),
    ] {
        assert_eq!(why.to_string(), said);
    }
}

#[tokio::test]
async fn says_who_it_is_and_which_door_in_headers() {
    let server = NoRelay::start().await;
    let way = server.way();
    let key = key();
    let (_, asked) = tokio::join!(phone(&way, &key), server.answers(404));
    let asked = asked.to_ascii_lowercase();
    assert!(asked.starts_with("get /v1/phone http/1.1\r\n"), "{asked}");
    for header in [
        format!("\r\nforge-place: {}\r\n", way.place),
        format!("\r\nforge-door: {}\r\n", way.door),
        format!("\r\nuser-agent: {END}\r\n"),
    ] {
        assert!(asked.contains(&header), "no {header:?} in {asked}");
    }
}

/// Any address but this Mac's own is reached by TLS, and nothing is said
/// before the relay has shown a certificate the system trusts.
#[tokio::test]
async fn says_nothing_to_a_relay_whose_certificate_nobody_signed() {
    let server = NoRelay::start().await;
    let way = Way {
        relay: server.not_named_as_here(),
        ..server.way()
    };
    let key = key();
    let (connected, heard) = tokio::join!(phone(&way, &key), server.with_a_certificate());
    let Err(LinkError::Unreachable(why)) = connected.map(drop) else {
        panic!("it took the certificate");
    };
    // Apple's errSecNotTrusted, and nothing else that's wrong with it.
    assert!(why.contains("-67843"), "{why}");
    assert_eq!(heard, b"");
}
