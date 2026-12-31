//! Forge Relay written again in Rust, on a port of this Mac
//! (docs/spec-relay.md §11.2).
//!
//! For tests that need a relay but neither Node nor a network. It passes
//! the cases the real one passes (`relay/test/cases.json`). It has no
//! limit for each address, which is Cloudflare's, and no hibernation. The
//! wire is `forge_phone::relay`'s; dropping a [`Relay`] cuts every
//! connection.

use forge_phone::relay::{
    CHANNEL, CONTROLS_A_MINUTE, FromMac, Hex, Id, PIECE, PIECES_A_MINUTE, Pass, PlaceKey, Refusal,
    RelayAddress, ToMac, Why, channel_of, place_id, with_channel,
};
use futures_util::{SinkExt, StreamExt};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Notify, mpsc};
use tokio::task::{JoinHandle, JoinSet};
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::handshake::derive_accept_key;
use tokio_tungstenite::tungstenite::protocol::{CloseFrame, Role};

/// The longest head of a request it reads.
const MOST_HEAD: u64 = 16 << 10;
/// How long an end may take to answer a close.
const FAREWELL: Duration = Duration::from_secs(5);

/// A running relay.
#[derive(Debug)]
pub struct Relay {
    address: SocketAddr,
    cut: Arc<Notify>,
    serving: JoinHandle<()>,
}

impl Relay {
    /// A relay that knows `passes`. With none, no Mac gets in.
    pub async fn start(passes: &[Pass]) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
        let address = listener.local_addr().expect("its address");
        let passes: Arc<[Pass]> = passes.into();
        let places = Places::default();
        let cut = Arc::new(Notify::new());
        let is_cut = Arc::clone(&cut);
        let serving = tokio::spawn(async move {
            // It owns the connections: they end when it does.
            let mut connections = JoinSet::new();
            loop {
                tokio::select! {
                    came = listener.accept() => {
                        let Ok((stream, _)) = came else { break };
                        connections.spawn(serve(stream, Arc::clone(&passes), places.clone()));
                        while connections.try_join_next().is_some() {}
                    }
                    () = is_cut.notified() => {
                        connections.shutdown().await;
                        places.lock().macs.clear();
                    }
                }
            }
        });
        Self {
            address,
            cut,
            serving,
        }
    }

    /// Cut every connection there is, without a word, as a network that's
    /// gone does. Whoever comes after that is let in.
    pub fn cut(&self) {
        self.cut.notify_one();
    }

    /// Where it listens: `ws://<address>/v1/…`.
    pub fn address(&self) -> SocketAddr {
        self.address
    }

    /// The same, as a pairing code names it.
    pub fn named(&self) -> RelayAddress {
        let address = self.address.to_string();
        address.parse().expect("an address and a port")
    }
}

impl Drop for Relay {
    fn drop(&mut self) {
        self.serving.abort();
    }
}

/// What a request asks for, once it may have it.
enum Asked {
    Health,
    Mac { place: Id },
    Phone { place: Id, door: Id },
}

struct Head {
    method: String,
    path: String,
    /// Names in lower case.
    headers: HashMap<String, String>,
}

impl Head {
    async fn read(stream: &mut BufReader<TcpStream>) -> Option<Self> {
        let mut lines = stream.take(MOST_HEAD).lines();
        let first = lines.next_line().await.ok()??;
        let mut words = first.split(' ');
        let method = words.next()?.to_string();
        let path = words.next()?.split('?').next()?.to_string();
        let mut headers = HashMap::new();
        loop {
            let line = lines.next_line().await.ok()??;
            if line.is_empty() {
                break;
            }
            let (name, value) = line.split_once(':')?;
            headers.insert(name.to_ascii_lowercase(), value.trim().to_string());
        }
        Some(Self {
            method,
            path,
            headers,
        })
    }

    fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).map(String::as_str)
    }

    fn hex<const N: usize>(&self, name: &str) -> Result<Hex<N>, Refusal> {
        self.header(name)
            .and_then(Hex::parse)
            .ok_or(Refusal::BadRequest)
    }

    fn asked(&self, passes: &[Pass]) -> Result<Asked, Refusal> {
        match self.path.as_str() {
            "/v1/health" => return Ok(Asked::Health),
            "/v1/mac" | "/v1/phone" => {}
            _ => return Err(Refusal::NotFound),
        }
        let upgrades = self
            .header("upgrade")
            .is_some_and(|to| to.eq_ignore_ascii_case("websocket"));
        if self.method != "GET" || !upgrades {
            return Err(Refusal::Upgrade);
        }
        if self.path == "/v1/phone" {
            return Ok(Asked::Phone {
                place: self.hex("forge-place")?,
                door: self.hex("forge-door")?,
            });
        }
        let pass = self
            .header("authorization")
            .and_then(|a| a.strip_prefix("Bearer "))
            .and_then(Hex::parse)
            .map(Pass);
        if !pass.is_some_and(|pass| passes.contains(&pass)) {
            return Err(Refusal::Pass);
        }
        let place = place_id(&PlaceKey(self.hex("forge-place-key")?));
        Ok(Asked::Mac { place })
    }
}

async fn serve(stream: TcpStream, passes: Arc<[Pass]>, places: Places) {
    let mut stream = BufReader::new(stream);
    let Some(head) = Head::read(&mut stream).await else {
        return;
    };
    let (line, mut to_say) = mpsc::unbounded_channel();
    let end = match head.asked(&passes) {
        Ok(Asked::Health) => return say(&mut stream, 200, r#"{"relay":1}"#).await,
        Err(refusal) => {
            let (status, word) = refusal.answer();
            return say(&mut stream, status, &format!(r#"{{"error":"{word}"}}"#)).await;
        }
        Ok(Asked::Mac { place }) => Some(places.lock().mac_came(place, line)),
        Ok(Asked::Phone { place, door }) => places.lock().phone_came(place, door, line),
    };
    let accept = derive_accept_key(head.header("sec-websocket-key").unwrap_or("").as_bytes());
    let upgrade = format!(
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
         Sec-WebSocket-Accept: {accept}\r\n\r\n"
    );
    // If it fails, so does the first read below, and the end has left.
    let _ = stream.write_all(upgrade.as_bytes()).await;
    let mut socket = WebSocketStream::from_raw_socket(stream, Role::Server, None).await;
    loop {
        tokio::select! {
            say = to_say.recv() => {
                // Its place let it go, and said so before.
                let Some(say) = say else { break };
                if socket.send(say).await.is_err() {
                    break;
                }
            }
            got = socket.next() => match (got, end) {
                (Some(Ok(Message::Text(text))), Some(end)) => places.lock().text(end, &text),
                (Some(Ok(Message::Binary(bytes))), Some(end)) => places.lock().bytes(end, &bytes),
                (None | Some(Err(_) | Ok(Message::Close(_))), _) => break,
                // Pings are answered by themselves.
                _ => {}
            },
        }
    }
    if let Some(end) = end {
        places.lock().left(end);
    }
    // Until its end has answered the close, or a socket shut too early
    // could lose it.
    let farewell = async { while let Some(Ok(_)) = socket.next().await {} };
    let _ = tokio::time::timeout(FAREWELL, farewell).await;
}

async fn say(stream: &mut BufReader<TcpStream>, status: u16, body: &str) {
    let answer = format!(
        "HTTP/1.1 {status} Relay\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\
         Connection: close\r\n\r\n{body}",
        body.len()
    );
    // Who asked may be gone.
    let _ = stream.write_all(answer.as_bytes()).await;
}

/// What goes to one end's socket. The place drops it once it closed it.
type Line = mpsc::UnboundedSender<Message>;

fn tell(line: &Line, what: Message) {
    // A connection that just ended takes nothing more, and says `left`.
    let _ = line.send(what);
}

fn close(line: &Line, why: Why) {
    let (code, word) = why.close();
    let frame = CloseFrame {
        code: code.into(),
        reason: word.into(),
    };
    tell(line, Message::Close(Some(frame)));
}

/// Whose a connection is. It says nothing once that was let go: a Mac's
/// number is never used again, nor a channel of the same Mac.
#[derive(Debug, Clone, Copy)]
struct End {
    place: Id,
    mac: u64,
    /// The phone's channel, or none for the Mac itself.
    ch: Option<u32>,
}

#[derive(Debug, Clone, Default)]
struct Places(Arc<Mutex<Open>>);

impl Places {
    fn lock(&self) -> MutexGuard<'_, Open> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The places a Mac holds open.
#[derive(Debug, Default)]
struct Open {
    macs: HashMap<Id, Mac>,
    /// The number of the last Mac that came.
    last: u64,
}

#[derive(Debug)]
struct Mac {
    number: u64,
    line: Line,
    doors: Option<Vec<Id>>,
    next: u32,
    phones: BTreeMap<u32, Phone>,
    said: Count,
    /// Channels never given out that it used, and was told are closed.
    told: BTreeSet<u32>,
}

#[derive(Debug)]
struct Phone {
    line: Line,
    door: Id,
    from: Count,
    to: Count,
}

impl Open {
    fn mac_came(&mut self, place: Id, line: Line) -> End {
        self.last += 1;
        let mac = Mac {
            number: self.last,
            line,
            doors: None,
            next: 1,
            phones: BTreeMap::new(),
            said: Count::default(),
            told: BTreeSet::new(),
        };
        if let Some(old) = self.macs.insert(place, mac) {
            old.end(Why::Replaced, Why::Again);
        }
        End {
            place,
            mac: self.last,
            ch: None,
        }
    }

    fn phone_came(&mut self, place: Id, door: Id, line: Line) -> Option<End> {
        let mac = self.macs.get_mut(&place);
        let Some((mac, doors)) = mac.and_then(|m| m.doors.clone().map(|doors| (m, doors))) else {
            close(&line, Why::NoMac);
            return None;
        };
        if !doors.contains(&door) {
            close(&line, Why::Door);
            return None;
        }
        mac.end_phones(Why::Replaced, |phone| phone.door == door);
        let ch = mac.next;
        mac.next += 1;
        let phone = Phone {
            line,
            door,
            from: Count::default(),
            to: Count::default(),
        };
        mac.phones.insert(ch, phone);
        // It may have to close this one, and how many phones come isn't up
        // to the Mac.
        mac.said.allow_one_more();
        mac.hear(&ToMac::Open { ch, door });
        Some(End {
            place,
            mac: mac.number,
            ch: Some(ch),
        })
    }

    /// The Mac `end` is or came to, unless that was let go.
    fn mac(&mut self, end: End) -> Option<&mut Mac> {
        self.macs
            .get_mut(&end.place)
            .filter(|mac| mac.number == end.mac)
    }

    fn end_mac(&mut self, end: End, why: Why) {
        if self.mac(end).is_some()
            && let Some(mac) = self.macs.remove(&end.place)
        {
            mac.end(why, Why::NoMac);
        }
    }

    fn text(&mut self, end: End, text: &str) {
        let Some(mac) = self.mac(end) else { return };
        if let Some(ch) = end.ch {
            return mac.end_phone(ch, Why::BadFrame);
        }
        if mac.said.is_over(CONTROLS_A_MINUTE) {
            return self.end_mac(end, Why::TooMany);
        }
        match FromMac::parse(text) {
            None => self.end_mac(end, Why::BadFrame),
            Some(FromMac::Close { ch }) => mac.end_phone(ch, Why::Closed),
            Some(FromMac::Doors { doors }) => {
                mac.end_phones(Why::Door, |phone| !doors.contains(&phone.door));
                mac.doors = Some(doors);
            }
        }
    }

    fn bytes(&mut self, end: End, bytes: &[u8]) {
        let Some(mac) = self.mac(end) else { return };
        if let Some(ch) = end.ch {
            return mac.phone_sent(ch, bytes);
        }
        if bytes.len() > CHANNEL + PIECE {
            return self.end_mac(end, Why::TooLarge);
        }
        match channel_of(bytes) {
            Some((ch, piece)) => mac.sent(ch, piece),
            None => self.end_mac(end, Why::BadFrame),
        }
    }

    /// An end closed its socket or lost it.
    fn left(&mut self, end: End) {
        match end.ch {
            None => self.end_mac(end, Why::Closed),
            Some(ch) => {
                if let Some(mac) = self.mac(end) {
                    mac.end_phone(ch, Why::Closed);
                }
            }
        }
    }
}

impl Mac {
    fn hear(&self, what: &ToMac) {
        let text = serde_json::to_string(what).expect("a control message is JSON");
        tell(&self.line, Message::text(text));
    }

    fn phone_sent(&mut self, ch: u32, piece: &[u8]) {
        let Some(phone) = self.phones.get_mut(&ch) else {
            return;
        };
        if piece.len() > PIECE {
            return self.end_phone(ch, Why::TooLarge);
        }
        if phone.from.is_over(PIECES_A_MINUTE) {
            return self.end_phone(ch, Why::TooMany);
        }
        tell(&self.line, Message::binary(with_channel(ch, piece)));
    }

    fn sent(&mut self, ch: u32, piece: &[u8]) {
        let Some(phone) = self.phones.get_mut(&ch) else {
            // One that was given out: it was told when the channel ended.
            let given = (1..self.next).contains(&ch);
            if !given && self.told.insert(ch) {
                self.hear(&ToMac::Closed { ch });
            }
            return;
        };
        if phone.to.is_over(PIECES_A_MINUTE) {
            return self.end_phone(ch, Why::TooMany);
        }
        tell(&phone.line, Message::binary(piece.to_vec()));
    }

    fn end_phone(&mut self, ch: u32, why: Why) {
        if let Some(phone) = self.phones.remove(&ch) {
            close(&phone.line, why);
            self.hear(&ToMac::Closed { ch });
        }
    }

    fn end_phones(&mut self, why: Why, which: impl Fn(&Phone) -> bool) {
        let ended = self.phones.iter().filter(|(_, phone)| which(phone));
        let ended: Vec<u32> = ended.map(|(ch, _)| *ch).collect();
        for ch in ended {
            self.end_phone(ch, why);
        }
    }

    /// End its connection, and its phones': the TLS they had was with it.
    fn end(self, why: Why, phones: Why) {
        close(&self.line, why);
        for phone in self.phones.values() {
            close(&phone.line, phones);
        }
    }
}

/// Messages in this minute.
#[derive(Debug, Default)]
struct Count {
    since: Option<Instant>,
    /// Less than none, once it was allowed more than it said.
    n: i64,
}

impl Count {
    /// Count one more: whether that's more than `most`.
    fn is_over(&mut self, most: u32) -> bool {
        self.start_over_after_a_minute();
        self.n += 1;
        self.n > i64::from(most)
    }

    fn allow_one_more(&mut self) {
        self.start_over_after_a_minute();
        self.n -= 1;
    }

    fn start_over_after_a_minute(&mut self) {
        let fresh = self
            .since
            .is_some_and(|since| since.elapsed() < Duration::from_secs(60));
        if !fresh {
            *self = Self {
                since: Some(Instant::now()),
                n: 0,
            };
        }
    }
}
