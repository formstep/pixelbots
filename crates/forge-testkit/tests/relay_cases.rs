//! The wire's cases (`relay/test/cases.json`, which says how to read them)
//! against `forge_testkit::relay`. `relay/test/cases.test.ts` runs the same
//! against the real relay.

use forge_phone::relay::{Hex, Id, Pass, PlaceKey, place_id, with_channel};
use forge_testkit::relay::Relay;
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::{WebSocketStream, client_async};

const CASES: &str = include_str!("../../../relay/test/cases.json");
const PATIENCE: Duration = Duration::from_secs(5);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Wire {
    #[serde(rename = "about")]
    _about: Vec<String>,
    vector: Vector,
    cases: Vec<Case>,
}

#[derive(Deserialize)]
struct Vector {
    key: Hex<32>,
    id: Id,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    name: String,
    only: Option<Only>,
    why: Option<String>,
    passes: Option<Passes>,
    steps: Vec<Step>,
}

/// The one relay that can take a case.
#[derive(Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Only {
    Workerd,
    Testkit,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Passes {
    None,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
struct Step {
    ask: Option<String>,
    method: Option<String>,
    upgrade: bool,
    headers: BTreeMap<String, String>,
    status: u16,
    body: Value,
    mac: Option<String>,
    phone: Option<String>,
    door: Option<String>,
    place: Option<String>,
    from: Option<String>,
    at: Option<String>,
    say: Option<Value>,
    text: Option<String>,
    ch: Option<u32>,
    bytes: Option<String>,
    size: Option<usize>,
    raw: Option<String>,
    times: Option<usize>,
    closed: Option<String>,
    code: u16,
    word: String,
    leave: Option<String>,
    settle: Option<String>,
}

impl Step {
    /// The bytes it names, with their channel if it gives one.
    fn bytes(&self) -> Vec<u8> {
        if let Some(raw) = &self.raw {
            let pairs = raw.as_bytes().chunks(2);
            return pairs
                .map(|pair| {
                    let pair = std::str::from_utf8(pair).expect("hex");
                    u8::from_str_radix(pair, 16).expect("hex")
                })
                .collect();
        }
        let piece = match (&self.bytes, self.size) {
            (Some(text), None) => text.clone().into_bytes(),
            (None, Some(size)) => vec![0x5a; size],
            _ => panic!("it names no bytes: {self:?}"),
        };
        match self.ch {
            Some(ch) => with_channel(ch, &piece),
            None => piece,
        }
    }
}

/// The places, doors and connections of one case, which no other shares.
struct Scene<'a> {
    name: &'a str,
    relay: &'a Relay,
    pass: Pass,
    ends: HashMap<String, WebSocketStream<TcpStream>>,
    unheard_of: u32,
}

impl Scene<'_> {
    fn named(&self, what: &str) -> [u8; 32] {
        Sha256::digest(format!("{}/{what}", self.name)).into()
    }

    fn key(&self, place: &str) -> PlaceKey {
        PlaceKey(Hex(self.named(&format!("place {place}"))))
    }

    fn door(&self, door: &str) -> Id {
        let hash = self.named(&format!("door {door}"));
        let mut id = [0; 16];
        id.copy_from_slice(&hash[..16]);
        Hex(id)
    }

    /// `text` with its {names} filled in. Other braces are JSON's.
    fn filled(&self, text: &str) -> String {
        let mut out = String::new();
        let mut rest = text;
        while let Some((before, after)) = rest.split_once('{') {
            out.push_str(before);
            let named = after.split_once('}');
            let filled = named.and_then(|(name, _)| self.value(name));
            if let (Some(value), Some((_, after))) = (filled, named) {
                out.push_str(&value);
                rest = after;
            } else {
                out.push('{');
                rest = after;
            }
        }
        out + rest
    }

    fn value(&self, name: &str) -> Option<String> {
        if name == "pass" {
            return Some(self.pass.0.to_string());
        }
        let (kind, name) = name.split_once(':')?;
        match kind {
            "key" => Some(self.key(name).0.to_string()),
            "id" => Some(place_id(&self.key(name)).to_string()),
            "door" => Some(self.door(name).to_string()),
            "space" => Some(" ".repeat(name.parse().ok()?)),
            "wide" => Some("é".repeat(name.parse().ok()?)),
            _ => None,
        }
    }

    fn end(&mut self, name: &str) -> &mut WebSocketStream<TcpStream> {
        self.ends.get_mut(name).expect("an end of that name")
    }

    async fn next(&mut self, name: &str) -> Message {
        let next = tokio::time::timeout(PATIENCE, self.end(name).next()).await;
        let got = next.expect("something comes").expect("it's open");
        got.expect("a message")
    }

    async fn connect(&mut self, name: &str, path: &str, headers: &[(&'static str, String)]) {
        let address = self.relay.address();
        let mut request = format!("ws://{address}{path}")
            .into_client_request()
            .expect("a request");
        for (header, value) in headers {
            let value = value.parse().expect("a header's value");
            request.headers_mut().insert(*header, value);
        }
        let stream = TcpStream::connect(address).await.expect("the relay");
        let (socket, _) = client_async(request, stream).await.expect("an upgrade");
        self.ends.insert(name.to_string(), socket);
    }

    /// The status and the body of the answer to one request.
    async fn ask(&self, path: &str, step: &Step) -> (u16, Value) {
        let method = step.method.as_deref().unwrap_or("GET");
        let mut request = format!("{method} {path} HTTP/1.1\r\nHost: relay\r\n");
        if step.upgrade {
            request += "Upgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\n\
                        Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n";
        }
        for (name, value) in &step.headers {
            for part in [name, ": ", &self.filled(value), "\r\n"] {
                request += part;
            }
        }
        request += "\r\n";
        let address = self.relay.address();
        let mut stream = TcpStream::connect(address).await.expect("the relay");
        stream.write_all(request.as_bytes()).await.expect("sent");
        let mut answer = String::new();
        let read = tokio::time::timeout(PATIENCE, stream.read_to_string(&mut answer)).await;
        read.expect("it ends the connection").expect("text");
        let (head, body) = answer.split_once("\r\n\r\n").expect("a head and a body");
        let status = head.split(' ').nth(1).expect("a status");
        (
            status.parse().expect("a number"),
            serde_json::from_str(body).expect("JSON"),
        )
    }

    async fn take(&mut self, step: &Step) {
        let place = step.place.as_deref().unwrap_or("home");
        if let Some(path) = &step.ask {
            let answer = self.ask(path, step).await;
            assert_eq!(answer, (step.status, step.body.clone()));
        } else if let Some(name) = &step.mac {
            let headers = [
                ("Authorization", format!("Bearer {}", self.pass.0)),
                ("Forge-Place-Key", self.key(place).0.to_string()),
            ];
            self.connect(name, "/v1/mac", &headers).await;
        } else if let Some(name) = &step.phone {
            let door = step.door.as_deref().expect("a door");
            let headers = [
                ("Forge-Place", place_id(&self.key(place)).to_string()),
                ("Forge-Door", self.door(door).to_string()),
            ];
            self.connect(name, "/v1/phone", &headers).await;
        } else if let Some(name) = &step.from {
            let what = match (&step.say, &step.text) {
                (Some(say), None) => Message::text(self.filled(&say.to_string())),
                (None, Some(text)) => Message::text(self.filled(text)),
                _ => Message::binary(step.bytes()),
            };
            self.end(name).send(what).await.expect("sent");
        } else if let Some(name) = &step.at {
            match (self.next(name).await, &step.say) {
                (Message::Text(text), Some(say)) => {
                    let got: Value = serde_json::from_str(&text).expect("JSON");
                    let wanted: Value =
                        serde_json::from_str(&self.filled(&say.to_string())).expect("JSON");
                    assert_eq!(got, wanted);
                }
                (Message::Binary(got), None) => {
                    assert!(got == step.bytes(), "{} other bytes", got.len());
                }
                (got, _) => panic!("it got {got:?}"),
            }
        } else if let Some(name) = &step.closed {
            let Message::Close(Some(frame)) = self.next(name).await else {
                panic!("it got something else than a close");
            };
            let got = (u16::from(frame.code), frame.reason.as_str());
            assert_eq!(got, (step.code, step.word.as_str()));
        } else if let Some(name) = &step.leave {
            self.end(name).close(None).await.expect("closed");
        } else if let Some(name) = &step.settle {
            self.settle(name).await;
        } else {
            panic!("a step that says nothing");
        }
    }

    async fn settle(&mut self, name: &str) {
        self.unheard_of += 1;
        let ch = self.unheard_of;
        let frame = Message::binary(with_channel(ch, b""));
        self.end(name).send(frame).await.expect("sent");
        let Message::Text(got) = self.next(name).await else {
            panic!("bytes were on their way to {name}");
        };
        let got: Value = serde_json::from_str(&got).expect("JSON");
        assert_eq!(got, serde_json::json!({ "t": "closed", "ch": ch }));
    }
}

#[tokio::test]
async fn relay_cases() {
    let all: Wire = serde_json::from_str(CASES).expect("the cases");
    assert_eq!(
        place_id(&PlaceKey(all.vector.key)).to_string(),
        all.vector.id.to_string()
    );
    let pass = Pass(Hex([0xa5; 32]));
    let open = Relay::start(&[Pass(Hex([1; 32])), pass]).await;
    let closed = Relay::start(&[]).await;
    for case in &all.cases {
        assert_eq!(case.only.is_some(), case.why.is_some(), "{}", case.name);
        if case.only == Some(Only::Workerd) {
            println!(
                "not for this relay: {} ({})",
                case.name,
                case.why.as_deref().unwrap_or("")
            );
            continue;
        }
        println!("case: {}", case.name);
        let mut scene = Scene {
            name: &case.name,
            relay: match case.passes {
                Some(Passes::None) => &closed,
                None => &open,
            },
            pass,
            ends: HashMap::new(),
            unheard_of: 4_000_000_000,
        };
        for step in &case.steps {
            // Shown only when it fails, as the last one.
            println!("  {}", shown(step));
            for _ in 0..step.times.unwrap_or(1) {
                scene.take(step).await;
            }
        }
    }
}

/// A step in one line, without what it doesn't say.
fn shown(step: &Step) -> String {
    let verb = [
        ("ask", &step.ask),
        ("mac", &step.mac),
        ("phone", &step.phone),
        ("from", &step.from),
        ("at", &step.at),
        ("closed", &step.closed),
        ("leave", &step.leave),
        ("settle", &step.settle),
    ];
    let verb = verb
        .iter()
        .find_map(|(verb, who)| who.as_ref().map(|who| format!("{verb} {who}")));
    let what = step.say.as_ref().map(Value::to_string);
    format!(
        "{} {} {:?}",
        verb.unwrap_or_default(),
        what.unwrap_or_default(),
        step.headers
    )
}
