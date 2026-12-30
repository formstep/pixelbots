//! A Mac's end without forged: it opens a place on a relay, serves the
//! phones that come by its doors, and answers only what a test tells it to.

use forge_phone::keys::{MacKey, PublicKey, Signs};
use forge_phone::link::{FromRelay, LinkError, MacLink, Outbox};
use forge_phone::pairing::{PairingCode, PairingSecret};
use forge_phone::relay::{FromMac, Id, Pass, PlaceKey, RelayAddress, ToMac, place_id};
use forge_phone::{Channel, Error, Peer};
use std::collections::{BTreeMap, VecDeque};

/// What a test sees of its phones, in the order it came.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Seen {
    /// A phone came in by that door, on this channel.
    Came(u32, Id),
    Line(u32, String),
    /// A phone ended its connection as TLS does, or was refused for that.
    Ended(u32, Error),
    /// Its socket went without a word of TLS.
    Cut(u32),
}

#[derive(Debug)]
enum Out {
    Say(FromMac),
    Piece(u32, Vec<u8>),
}

#[derive(Debug)]
pub struct FakeMac {
    link: MacLink,
    outbox: Outbox,
    key: MacKey,
    relay: RelayAddress,
    place: Id,
    doors: BTreeMap<Id, Peer>,
    phones: BTreeMap<u32, Channel>,
    /// What goes to the relay, in order. It goes out while the link is
    /// asked for what comes next, which has room for one message ahead.
    out: VecDeque<Out>,
    seen: VecDeque<Seen>,
    /// The last channel it asked for that the relay never gave out.
    unheard_of: u32,
}

impl FakeMac {
    /// Open the place of `place_key` on `relay`, with no door.
    pub async fn open(
        relay: &RelayAddress,
        pass: &Pass,
        place_key: &PlaceKey,
        key: MacKey,
    ) -> Result<Self, LinkError> {
        let (link, outbox) = MacLink::connect(relay, "forged/test", pass, place_key).await?;
        Ok(Self {
            link,
            outbox,
            key,
            relay: relay.clone(),
            place: place_id(place_key),
            doors: BTreeMap::new(),
            phones: BTreeMap::new(),
            out: VecDeque::new(),
            seen: VecDeque::new(),
            unheard_of: u32::MAX,
        })
    }

    /// Open these doors and close all others. The relay has done so when
    /// this returns.
    pub async fn doors(&mut self, doors: &[(Id, Peer)]) {
        self.doors = doors.iter().copied().collect();
        let doors = self.doors.keys().copied().collect();
        self.out.push_back(Out::Say(FromMac::Doors { doors }));
        // The relay says once of each channel it never gave that it's
        // closed, and it does what it's told in order.
        self.unheard_of -= 1;
        let ch = self.unheard_of;
        self.out.push_back(Out::Piece(ch, Vec::new()));
        loop {
            let got = self.got().await.expect("the relay is there");
            if got == FromRelay::Control(ToMac::Closed { ch }) {
                break;
            }
            self.take(got);
        }
    }

    /// The code that brings a phone to the door of `secret`.
    pub fn code(&self, secret: PairingSecret) -> PairingCode {
        PairingCode {
            place: self.place,
            mac: self.key().hash(),
            secret,
            relay: self.relay.clone(),
        }
    }

    pub fn key(&self) -> PublicKey {
        self.key.public_key()
    }

    pub fn phone(&self, ch: u32) -> &Channel {
        self.phones.get(&ch).expect("a phone on that channel")
    }

    /// Queue a line. It goes out while [`next`](Self::next) waits.
    pub fn send(&mut self, ch: u32, line: &str) {
        let phone = self.phones.get_mut(&ch).expect("a phone on that channel");
        phone.send_line(line).expect("an open channel");
        self.collect(ch);
    }

    /// End a phone's connection as TLS does.
    pub fn end(&mut self, ch: u32) {
        let phone = self.phones.get_mut(&ch).expect("a phone on that channel");
        phone.close();
        self.collect(ch);
    }

    /// Tell the relay to close a phone's socket, while [`next`](Self::next)
    /// waits.
    pub fn cut(&mut self, ch: u32) {
        self.out.push_back(Out::Say(FromMac::Close { ch }));
    }

    /// What comes next, whether from a phone or the relay's end.
    pub async fn next(&mut self) -> Result<Seen, LinkError> {
        loop {
            if let Some(seen) = self.seen.pop_front() {
                return Ok(seen);
            }
            let got = self.got().await?;
            self.take(got);
        }
    }

    /// What comes next from the relay. What's to go there goes meanwhile: a
    /// full outbox empties only while the link is asked.
    async fn got(&mut self) -> Result<FromRelay, LinkError> {
        loop {
            tokio::select! {
                sent = send(&self.outbox, self.out.front()) => {
                    sent?;
                    self.out.pop_front();
                }
                got = self.link.next() => return got,
            }
        }
    }

    /// The next line of a phone; who came or left before it doesn't matter.
    pub async fn next_line(&mut self) -> (u32, String) {
        loop {
            if let Seen::Line(ch, line) = self.next().await.expect("the relay is there") {
                return (ch, line);
            }
        }
    }

    /// Send what's queued and leave the relay.
    pub async fn close(mut self) {
        while !self.out.is_empty() {
            tokio::select! {
                sent = send(&self.outbox, self.out.front()) => {
                    sent.expect("the link is there");
                    self.out.pop_front();
                }
                got = self.link.next() => drop(got.expect("the relay is there")),
            }
        }
        self.link.close().await;
    }

    fn take(&mut self, got: FromRelay) {
        match got {
            FromRelay::Control(ToMac::Open { ch, door }) => {
                let peer = self.doors.get(&door).expect("a door it opened");
                let channel = Channel::mac(&self.key, *peer).expect("a channel");
                self.phones.insert(ch, channel);
                self.seen.push_back(Seen::Came(ch, door));
            }
            FromRelay::Control(ToMac::Closed { ch }) => {
                if let Some(mut phone) = self.phones.remove(&ch)
                    && phone.next_line() == Ok(None)
                {
                    self.seen.push_back(Seen::Cut(ch));
                }
            }
            FromRelay::Piece(ch, bytes) => self.piece(ch, &bytes),
            FromRelay::Heard(_) => {}
        }
    }

    fn piece(&mut self, ch: u32, bytes: &[u8]) {
        let Some(phone) = self.phones.get_mut(&ch) else {
            return;
        };
        // What it says is kept, and said again below.
        let _ = phone.received(bytes);
        loop {
            match phone.next_line() {
                Ok(Some(line)) => self.seen.push_back(Seen::Line(ch, line)),
                Ok(None) => break,
                Err(why) => {
                    self.seen.push_back(Seen::Ended(ch, why));
                    break;
                }
            }
        }
        self.collect(ch);
    }

    fn collect(&mut self, ch: u32) {
        let phone = self.phones.get_mut(&ch).expect("a phone on that channel");
        while let Some(piece) = phone.to_send() {
            self.out.push_back(Out::Piece(ch, piece));
        }
    }
}

/// Queue `what` for the relay; with nothing to send, it never ends.
async fn send(outbox: &Outbox, what: Option<&Out>) -> Result<(), LinkError> {
    match what {
        Some(Out::Say(what)) => outbox.say(what).await,
        Some(Out::Piece(ch, piece)) => outbox.piece(*ch, piece).await,
        None => std::future::pending().await,
    }
}
