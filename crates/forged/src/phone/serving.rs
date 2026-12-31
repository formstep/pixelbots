//! One channel of a phone (docs/spec-relay.md §5.2, §5.7): its TLS, whom it
//! has to prove to be, and how long it may take for what.
//!
//! It has no socket and no clock, and waits for nothing: that's its task's,
//! in `channels`. Each line of a paired phone goes through the gate of
//! `calls` here, and nowhere else.

use super::calls::{Call, Door, Hello, Session};
use super::handlers::Calls;
use super::state::Expected;
use super::writes::Write;
use forge_phone::keys::{MacKey, PublicKey};
use forge_phone::relay::{HANDSHAKE_WITHIN, Id};
use forge_phone::{Channel, Error, Peer};
use forge_proto::{Incoming, Request, Response, RpcError, code, decode, encode, method};
use std::sync::Arc;
use std::time::Duration;
use tokio::time::Instant;

/// How long a phone may take.
#[derive(Debug, Clone, Copy)]
pub(super) struct Within {
    /// For the handshake, and then again for the hello.
    pub(super) begin: Duration,
    /// For its next line, once its hello was answered.
    pub(super) silence: Duration,
}

impl Default for Within {
    fn default() -> Self {
        Self {
            begin: HANDSHAKE_WITHIN,
            silence: Duration::from_secs(60),
        }
    }
}

/// Whose channel it is.
#[derive(Debug)]
enum By {
    Phone { number: u32, session: Session },
    Pairing,
}

/// What a line of a paired phone comes to.
#[derive(Debug)]
pub(super) enum Said {
    /// Its hello. Once the answer to it is queued, say so with
    /// [`Served::hello_answered`].
    Hello(u64, Hello),
    /// A read the gate let through.
    Read(Request),
    /// A write it let through.
    Write(Write),
    /// What to answer in place of doing it.
    Refused(Response),
}

#[derive(Debug)]
pub(super) struct Served {
    pub(super) door: Id,
    by: By,
    channel: Channel,
    /// The key it proved.
    proven: Option<PublicKey>,
    /// When it's given up. `None`: its pairing's time is counted elsewhere.
    until: Option<Instant>,
    within: Within,
}

impl Served {
    /// A channel that came in by `door` at `now`, where `who` is expected.
    pub(super) fn new(
        mac: &MacKey,
        door: Id,
        who: Expected,
        within: Within,
        now: Instant,
    ) -> Result<Self, Error> {
        let (peer, by) = match who {
            Expected::Phone(number, key) => {
                let session = Session::new(Door::Regular);
                (Peer::Paired(key), By::Phone { number, session })
            }
            Expected::Pairing => (Peer::Pairing, By::Pairing),
        };
        Ok(Self {
            door,
            by,
            channel: Channel::mac(mac, peer)?,
            proven: None,
            until: Some(now + within.begin),
            within,
        })
    }

    /// The paired phone's number. `None`: it's a pairing's.
    pub(super) fn number(&self) -> Option<u32> {
        match self.by {
            By::Phone { number, .. } => Some(number),
            By::Pairing => None,
        }
    }

    pub(super) fn proven(&self) -> Option<PublicKey> {
        self.proven
    }

    pub(super) fn until(&self) -> Option<Instant> {
        self.until
    }

    /// Bytes of the phone. Whether it has now proved its key. What went
    /// wrong, [`Self::next_line`] says.
    pub(super) fn received(&mut self, bytes: &[u8], now: Instant) -> bool {
        let _ = self.channel.received(bytes);
        let is_new = self.proven.is_none() && self.channel.peer().is_some();
        if is_new {
            self.proven = self.channel.peer();
            self.until = Some(now + self.within.begin);
        }
        is_new
    }

    pub(super) fn next_line(&mut self) -> Result<Option<String>, Error> {
        self.channel.next_line()
    }

    /// The pairing's rules have its line, and count its time from here.
    pub(super) fn has_asked(&mut self) {
        self.until = None;
    }

    /// The next message for the relay.
    pub(super) fn next_piece(&mut self) -> Option<Vec<u8>> {
        self.channel.to_send()
    }

    /// Answer a pairing's channel, and end it.
    pub(super) fn last_answer(&mut self, answer: &Response) -> Result<(), Error> {
        self.say(&encode(answer))?;
        self.close();
        Ok(())
    }

    /// End it as TLS does, behind what's in it.
    pub(super) fn close(&mut self) {
        self.channel.close();
    }

    /// `line` came on a paired phone's channel.
    pub(super) fn line(&mut self, line: &str, now: Instant) -> Said {
        let By::Phone { number, session } = &mut self.by else {
            let why = "a pairing channel can't make calls";
            return Said::Refused(Response::err(None, RpcError::new(code::FORBIDDEN, why)));
        };
        let req = decode(line).and_then(|incoming| match incoming {
            Incoming::Request(req) => Ok(req),
            Incoming::Notification(_) | Incoming::Response(_) => Err(RpcError::new(
                code::INVALID_REQUEST,
                "a phone sends requests alone",
            )),
        });
        // Not a line that keeps one without a hello in.
        if session.is_reading() {
            self.until = Some(now + self.within.silence);
        }
        let (id, refused) = match req {
            Ok(req) => match session.check(&req) {
                Ok(Call::Hello(hello)) => return Said::Hello(req.id, hello),
                Ok(Call::Read(read)) => return Said::Read(read.clone()),
                Ok(Call::Write(write)) => return Said::Write(write),
                Err(why) => {
                    log_refused(*number, &req.method);
                    (Some(req.id), why)
                }
            },
            Err(why) => (None, why),
        };
        Said::Refused(Response::err(id, refused))
    }

    /// Something came that isn't read yet: count the silence from `now`,
    /// unless its hello wasn't answered. Whether the phone got more time.
    pub(super) fn gives_more_time(&mut self, now: Instant) -> bool {
        let is_in = self.is_in();
        if is_in {
            self.until = Some(now + self.within.silence);
        }
        is_in
    }

    /// Whether its hello wasn't answered in time. How long a phone may be
    /// silent after that is no part of it.
    pub(super) fn is_late_to_begin(&self, now: Instant) -> bool {
        !self.is_in() && self.until.is_some_and(|until| until <= now)
    }

    /// Whether it's a paired phone whose hello was answered.
    pub(super) fn is_in(&self) -> bool {
        matches!(&self.by, By::Phone { session, .. } if session.is_reading())
    }

    /// The answer to its `hello` is queued.
    pub(super) fn hello_answered(&mut self, hello: &Hello, now: Instant) {
        if let By::Phone { session, .. } = &mut self.by {
            session.hello_answered(hello);
        }
        self.until = Some(now + self.within.silence);
    }

    /// Put a line for the phone in its channel.
    pub(super) fn say(&mut self, line: &str) -> Result<(), Error> {
        self.channel.send_line(line.trim_end())
    }
}

fn log_refused(number: u32, method: &str) {
    // One that's no method is the phone's own words.
    let known = method::ALL.iter().find(|name| **name == method);
    let method = known.unwrap_or(&"none of forged's");
    tracing::info!(number, method, "refused a phone's call");
}

/// How phones are served.
#[derive(Clone)]
pub(super) struct Service {
    pub(super) within: Within,
    /// How late a timer may be by the wall clock. Later, the Mac slept, and
    /// its connection to the relay counts as lost.
    pub(super) late: Duration,
    pub(super) calls: Arc<dyn Calls>,
}

/// The other end is a channel in memory, with keys made for the test.
#[cfg(test)]
mod tests {
    use super::*;
    use forge_phone::keys::Signs as _;
    use forge_phone::relay::Hex;
    use forge_proto::phone::HelloResult;
    use serde_json::json;

    const HELLO: &str = r#"{"jsonrpc":"2.0","id":1,"method":"session.hello","params":{"client":"forge-ios/test","phone":1}}"#;

    /// A phone's end and the Mac's of one channel, opened at `now`.
    fn ends(now: Instant) -> (Channel, Served) {
        let (mac, phone) = (MacKey::generate().unwrap(), MacKey::generate().unwrap());
        let who = Expected::Phone(1, phone.public_key());
        let within = Within::default();
        let served = Served::new(&mac, Hex([1; 16]), who, within, now).unwrap();
        let phone = Channel::phone(mac.public_key().hash(), Arc::new(phone)).unwrap();
        (phone, served)
    }

    /// Bring over what both have to send. Whether the phone proved its key.
    fn pass(phone: &mut Channel, served: &mut Served, now: Instant) -> bool {
        let mut is_new = false;
        loop {
            let mut idle = true;
            while let Some(piece) = phone.to_send() {
                is_new |= served.received(&piece, now);
                idle = false;
            }
            while let Some(piece) = served.next_piece() {
                phone.received(&piece).unwrap();
                idle = false;
            }
            if idle {
                return is_new;
            }
        }
    }

    fn welcomed(now: Instant) -> (Channel, Served) {
        let (mut phone, mut served) = ends(now);
        assert!(pass(&mut phone, &mut served, now));
        let Said::Hello(id, hello) = served.line(HELLO, now) else {
            panic!("it's its hello");
        };
        let answer = HelloResult {
            daemon_version: "0".into(),
            phone: 1,
            min_phone: 1,
            mac: "studio".into(),
            relay: "relay.example".into(),
            signed_answers: true,
            number: 1,
            push: false,
            paired: None,
        };
        served.say(&encode(&Response::ok(id, answer))).unwrap();
        served.hello_answered(&hello, now);
        (phone, served)
    }

    /// The phone says `line`, and is told what's refused.
    fn says(served: &mut Served, line: &str, now: Instant) -> Result<(), Error> {
        let Said::Refused(why) = served.line(line, now) else {
            panic!("it's refused");
        };
        served.say(&encode(&why))
    }

    /// 10 seconds for the handshake and 10 more for the hello, whatever else
    /// it says; then 60 without a line.
    #[test]
    fn a_channel_has_so_long_and_no_longer() {
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        let (mut phone, mut served) = ends(start);
        assert_eq!(served.until(), Some(at(10)), "for the handshake");
        assert!(pass(&mut phone, &mut served, at(9)));
        assert_eq!(served.until(), Some(at(19)), "for the hello");
        let refused = r#"{"jsonrpc":"2.0","id":1,"method":"run.list"}"#;
        says(&mut served, refused, at(18)).unwrap();
        assert_eq!(served.until(), Some(at(19)), "it's still no hello");

        let (_phone, mut served) = welcomed(start);
        assert_eq!(served.until(), Some(at(60)), "for its next line");
        served.line(refused, at(59));
        assert_eq!(served.until(), Some(at(119)));
    }

    /// A phone that asks and reads no answer isn't kept in memory without
    /// an end, and no answer is left out.
    #[test]
    fn a_channel_that_takes_no_answers_is_given_up() {
        let now = Instant::now();
        let (_phone, mut served) = welcomed(now);
        let long = json!({ "jsonrpc": "2.0", "id": 2, "method": "x".repeat(1 << 20) });
        let long = long.to_string();
        let given_up = (0..20).find_map(|_| says(&mut served, &long, now).err());
        assert_eq!(given_up, Some(Error::Full));
    }

    #[test]
    fn a_line_that_is_no_request_is_refused() {
        let now = Instant::now();
        let (mut phone, mut served) = welcomed(now);
        pass(&mut phone, &mut served, now);
        phone.next_line().unwrap().expect("its hello's answer");
        for line in ["nothing", r#"{"jsonrpc":"2.0","method":"event"}"#] {
            says(&mut served, line, now).unwrap();
            pass(&mut phone, &mut served, now);
            let said = phone.next_line().unwrap().expect("an answer");
            assert!(said.contains(r#""id":null"#), "{said}");
            assert!(said.contains(r#""error""#), "{said}");
        }
    }
}
