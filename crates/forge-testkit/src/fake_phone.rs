//! A paired phone without an iPhone (docs/spec-relay.md §11.2), for tests
//! and as `forge-fake-phone` for trying Forge by hand.
//!
//! It pairs, calls and listens as the app does. Its keys are files where a
//! phone has the Secure Enclave, so it's no way to use Forge.

use forge_phone::answer::{Answer, Answered, RequestId};
use forge_phone::keys::{KeyError, KeyHash, MacKey, SignError, Signs};
use forge_phone::link::{LinkError, PhoneLink, Way};
use forge_phone::pairing::{PairingCode, digits};
use forge_phone::relay::{DOOR_HEADER, Hex, Id, PHONE_PATH, PLACE_HEADER, RelayAddress, Why};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::fs::{self, DirBuilder, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpStream;
use tokio::time::{Instant, timeout_at};
use tokio_tungstenite::client_async;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

/// What it calls itself, to the relay and to the Mac.
const END: &str = concat!("forge-ios/", env!("CARGO_PKG_VERSION"));
/// The phone surface's version it speaks.
const VERSION: u32 = 1;
/// Between two pings of the Mac, which are lines of the protocol.
const PING_EVERY: Duration = Duration::from_secs(20);
const ANSWER_WITHIN: Duration = Duration::from_secs(10);

const CONNECTION_KEY: &str = "connection.pk8";
const ANSWER_KEY: &str = "answer.pk8";
const PAIRING: &str = "phone.json";

#[derive(Debug, thiserror::Error)]
pub enum PhoneError {
    #[error(transparent)]
    Link(#[from] LinkError),
    /// The Mac answered with an error.
    #[error("the Mac refused ({code}): {message}")]
    Refused { code: i64, message: String },
    /// It answered with something else than what was asked.
    #[error("the Mac answered something else: {0}")]
    Odd(String),
    #[error("the Mac isn't answering")]
    NotAnswering,
    #[error("a key: {0}")]
    Key(#[from] KeyError),
    #[error(transparent)]
    Sign(#[from] SignError),
    #[error("this phone's files: {0}")]
    Files(#[from] io::Error),
}

/// A phone that was paired: its keys and its way to the Mac.
#[derive(Debug)]
pub struct FakePhone {
    connection: MacKey,
    /// What it signs answers with.
    answer: MacKey,
    way: Way,
    pub number: u64,
}

/// What it keeps of its pairing beside the keys.
#[derive(Serialize, Deserialize)]
struct Kept {
    relay: RelayAddress,
    place: Id,
    door: Id,
    mac: Hex<32>,
    number: u64,
}

/// The way by the pairing door of `code`.
pub fn pairing_way(code: &PairingCode) -> Way {
    Way {
        relay: code.relay.clone(),
        place: code.place,
        door: code.secret.door(),
        mac: code.mac,
    }
}

/// Come in by a door, say nothing, not even TLS, and wait until the relay
/// closes the socket: why it did.
///
/// # Panics
///
/// If the relay can't be reached.
pub async fn mute(way: &Way) -> Option<Why> {
    let url = format!("ws://{}{PHONE_PATH}", way.relay);
    let mut request = url.into_client_request().expect("a request");
    for (name, id) in [(PLACE_HEADER, way.place), (DOOR_HEADER, way.door)] {
        let id = id.to_string().parse().expect("hex");
        request.headers_mut().insert(name, id);
    }
    let stream = TcpStream::connect(way.relay.as_str()).await.expect("there");
    let (mut socket, _) = client_async(request, stream).await.expect("an upgrade");
    loop {
        if let Message::Close(frame) = socket.next().await?.ok()? {
            return Why::of(frame?.code.into());
        }
    }
}

impl FakePhone {
    /// Its way to the Mac.
    pub fn way(&self) -> &Way {
        &self.way
    }

    /// Connect by its own door and say hello.
    pub async fn connect(&self) -> Result<Connected, PhoneError> {
        let key = Arc::new(self.connection.clone());
        let mut mac = Connected::by(&self.way, key).await?;
        mac.call("session.hello", hello()).await?;
        Ok(mac)
    }

    /// The params of its `answer` to `ask` of `factory`, as `approval.get`
    /// gave it, under a new id: signed, as after Face ID, if the ask says
    /// what it showed.
    pub fn answers(&self, factory: &str, ask: &Value, answer: Answer) -> Result<Value, PhoneError> {
        let odd = || PhoneError::Odd(ask.to_string());
        let (approval, request_id) = (ask["id"].as_u64().ok_or_else(odd)?, request_id());
        let word = match answer {
            Answer::Once => "once",
            Answer::Deny => "deny",
        };
        let mut params = json!({ "factory": factory, "id": approval, "answer": word });
        if let Some(shown) = ask["shown"].as_str() {
            let hash = Hex::parse(shown).ok_or_else(odd)?;
            let answered = Answered {
                mac: &self.way.mac,
                factory,
                approval,
                answer,
                shown: &hash,
                request: RequestId::parse(&request_id).expect("it's a UUID"),
            };
            let message = answered.message().map_err(|_too_long| odd())?;
            let signature = base64(&self.answer.sign(&message)?);
            params["signed"] = json!({ "shown": shown, "signature": signature });
        }
        params["request_id"] = request_id.into();
        Ok(params)
    }

    /// Keep it in `folder`, in place of the phone that's there. Only you
    /// can read it.
    pub fn save(&self, folder: &Path) -> Result<(), PhoneError> {
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(folder)?;
        let kept = Kept {
            relay: self.way.relay.clone(),
            place: self.way.place,
            door: self.way.door,
            mac: Hex(*self.way.mac.as_bytes()),
            number: self.number,
        };
        let kept = serde_json::to_vec_pretty(&kept).expect("it's JSON");
        for (name, bytes) in [
            (CONNECTION_KEY, self.connection.to_pkcs8()?),
            (ANSWER_KEY, self.answer.to_pkcs8()?),
            (PAIRING, kept),
        ] {
            let path = folder.join(name);
            // Made anew, so that nobody else could read it before.
            if path.exists() {
                fs::remove_file(&path)?;
            }
            let file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(path);
            file?.write_all(&bytes)?;
        }
        Ok(())
    }

    pub fn load(folder: &Path) -> Result<Self, PhoneError> {
        let kept: Kept =
            serde_json::from_slice(&fs::read(folder.join(PAIRING))?).map_err(io::Error::from)?;
        Ok(Self {
            connection: MacKey::from_pkcs8(&fs::read(folder.join(CONNECTION_KEY))?)?,
            answer: MacKey::from_pkcs8(&fs::read(folder.join(ANSWER_KEY))?)?,
            way: Way {
                relay: kept.relay,
                place: kept.place,
                door: kept.door,
                mac: KeyHash::new(kept.mac.0),
            },
            number: kept.number,
        })
    }
}

/// A phone that asked to be paired, and shows its digits.
#[derive(Debug)]
pub struct Asking {
    connection: MacKey,
    answer: MacKey,
    code: PairingCode,
    mac: Connected,
    /// The number of its hello.
    hello: u64,
    pub digits: String,
}

impl Asking {
    /// Make two keys, come in by the pairing door and ask.
    pub async fn start(code: PairingCode, name: &str) -> Result<Self, PhoneError> {
        let (connection, answer) = (MacKey::generate()?, MacKey::generate()?);
        let way = pairing_way(&code);
        let mut mac = Connected::by(&way, Arc::new(connection.clone())).await?;
        let mut params = hello();
        params["pair"] = json!({
            "secret": code.secret.to_hex(),
            "name": name,
            "answer_key": base64(answer.public_key().as_der()),
        });
        let hello = mac.ask("session.hello", &params)?;
        let digits = digits(
            &mac.link.mac_key(),
            &connection.public_key(),
            Some(&answer.public_key()),
            &code.secret,
        );
        Ok(Self {
            connection,
            answer,
            code,
            mac,
            hello,
            digits,
        })
    }

    /// Wait for the answer at the Mac. A phone that gets none forgets its
    /// keys; one that's paired must [`connect`](FakePhone::connect) next, or
    /// the Mac forgets it.
    pub async fn wait(mut self) -> Result<FakePhone, PhoneError> {
        let answer = self.mac.answer(self.hello).await?;
        let paired: Option<Paired> = serde_json::from_value(answer["paired"].clone()).ok();
        let paired = paired.ok_or_else(|| PhoneError::Odd(answer.to_string()))?;
        self.mac.close().await;
        Ok(FakePhone {
            connection: self.connection,
            answer: self.answer,
            way: Way {
                relay: self.code.relay,
                place: self.code.place,
                door: paired.door,
                mac: self.code.mac,
            },
            number: paired.number,
        })
    }
}

#[derive(Deserialize)]
struct Paired {
    number: u64,
    door: Id,
}

/// A phone's connection, over which it calls the Mac.
#[derive(Debug)]
pub struct Connected {
    link: PhoneLink,
    /// The number of its last request.
    last: u64,
    /// Notifications that came while it waited for an answer.
    events: VecDeque<Value>,
    /// The ping that has no answer yet.
    ping: Option<u64>,
    /// When the next ping is due, or the answer to that one.
    due: Instant,
}

impl Connected {
    async fn by(way: &Way, key: Arc<dyn Signs>) -> Result<Self, PhoneError> {
        Ok(Self {
            link: PhoneLink::connect(way, END, key).await?,
            last: 0,
            events: VecDeque::new(),
            ping: None,
            due: Instant::now() + PING_EVERY,
        })
    }

    /// Call a method and wait for its answer.
    pub async fn call(&mut self, method: &str, params: Value) -> Result<Value, PhoneError> {
        let id = self.ask(method, &params)?;
        self.answer(id).await
    }

    /// The next notification. Meanwhile it asks every 20 seconds whether the
    /// Mac is still there, as the app does in front.
    pub async fn next_event(&mut self) -> Result<Value, PhoneError> {
        loop {
            if let Some(event) = self.events.pop_front() {
                return Ok(event);
            }
            // Also when events come all the time: the Mac wants a line.
            if self.ping.is_none() && Instant::now() >= self.due {
                self.ping = Some(self.ask("session.ping", &json!({}))?);
                self.due = Instant::now() + ANSWER_WITHIN;
            }
            match timeout_at(self.due, self.link.next_line()).await {
                // An answer nobody waits for any more is nobody's.
                Ok(line) => drop(self.heard(&line?)?),
                Err(_late) if self.ping.is_some() => return Err(PhoneError::NotAnswering),
                Err(_due) => {}
            }
        }
    }

    pub async fn close(self) {
        self.link.close().await;
    }

    fn ask(&mut self, method: &str, params: &Value) -> Result<u64, PhoneError> {
        self.last += 1;
        let line = json!({ "jsonrpc": "2.0", "id": self.last, "method": method, "params": params });
        self.link.send_line(&line.to_string())?;
        Ok(self.last)
    }

    async fn answer(&mut self, id: u64) -> Result<Value, PhoneError> {
        let mut said = loop {
            let line = self.link.next_line().await?;
            if let Some((to, said)) = self.heard(&line)?
                && to == id
            {
                break said;
            }
        };
        if let Some(result) = said.get_mut("result") {
            return Ok(result.take());
        }
        let error = &said["error"];
        match (error["code"].as_i64(), error["message"].as_str()) {
            (Some(code), Some(message)) => Err(PhoneError::Refused {
                code,
                message: message.to_string(),
            }),
            _ => Err(PhoneError::Odd(said.to_string())),
        }
    }

    /// Keep a notification, tick off a ping, and give any other answer with
    /// the number of its request.
    fn heard(&mut self, line: &str) -> Result<Option<(u64, Value)>, PhoneError> {
        let odd = || PhoneError::Odd(line.to_string());
        let said: Value = serde_json::from_str(line).map_err(|_no_json| odd())?;
        let Some(id) = said.get("id") else {
            self.events.push_back(said);
            return Ok(None);
        };
        let id = id.as_u64().ok_or_else(odd)?;
        if self.ping == Some(id) {
            self.ping = None;
            self.due = Instant::now() + PING_EVERY;
            return Ok(None);
        }
        Ok(Some((id, said)))
    }
}

/// A new UUID for a write, which goes with it each time it's sent.
pub fn request_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

fn hello() -> Value {
    json!({ "client": END, "phone": VERSION })
}

fn base64(bytes: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(bytes)
}
