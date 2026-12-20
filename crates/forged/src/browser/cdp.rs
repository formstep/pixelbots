//! The Chrome `DevTools` Protocol over the pipe Chrome was started with
//! (`--remote-debugging-pipe`): JSON messages, each ended by a NUL byte,
//! commands one way and replies and events the other. No port is opened,
//! so nothing else on this Mac can drive the browser.
//!
//! Every call waits until a time its caller gives, and no longer: how long
//! a call may take depends on what it waits for (Chrome, or a page), which
//! only the caller knows.

use serde_json::Value;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::sync::{mpsc, oneshot};
use tokio::time::Instant;

/// The largest message read: a screenshot's reply is the biggest.
const MAX_MESSAGE: usize = 64 * 1024 * 1024;

/// Why a command got no result.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CdpError {
    #[error("the browser has closed")]
    Closed,
    /// Chrome's own error for the command.
    #[error("{0}")]
    Chrome(String),
    /// The call's time passed before Chrome replied.
    #[error("Chrome gave no reply to {method} in {}", seconds(*.waited))]
    NoReply { method: String, waited: Duration },
}

/// `d` in seconds, to the tenth when it isn't whole: `2s`, `0.3s`.
pub fn seconds(d: Duration) -> String {
    let tenths = format!("{:.1}", d.as_secs_f64());
    format!("{}s", tenths.strip_suffix(".0").unwrap_or(&tenths))
}

/// Something Chrome tells without being asked, from the session it names.
#[derive(Debug, Clone)]
pub struct Event {
    pub method: String,
    pub params: Value,
    pub session: Option<String>,
}

/// The calls waiting for Chrome's reply, and whether it has closed: under
/// one lock, so no call starts to wait once the last reply has come.
#[derive(Debug, Default)]
struct Calls {
    replies: HashMap<u64, oneshot::Sender<Result<Value, CdpError>>>,
    closed: bool,
}

type Waiting = Arc<Mutex<Calls>>;

/// A call's place among the waiting, given back when the call ends: with
/// its reply, at its time, or dropped by whoever made it.
struct Place<'a> {
    waiting: &'a Waiting,
    id: u64,
}

impl Drop for Place<'_> {
    fn drop(&mut self) {
        lock(self.waiting).replies.remove(&self.id);
    }
}

/// A connection to one Chrome.
#[derive(Debug)]
pub struct Cdp {
    out: mpsc::UnboundedSender<Vec<u8>>,
    waiting: Waiting,
    next: AtomicU64,
}

impl Cdp {
    /// Talk to Chrome through `to` and `from`; its events come out of the
    /// receiver, in order, until it closes.
    pub fn start(
        to: impl AsyncWrite + Unpin + Send + 'static,
        from: impl AsyncRead + Unpin + Send + 'static,
    ) -> (Arc<Self>, mpsc::UnboundedReceiver<Event>) {
        let (out, mut outgoing) = mpsc::unbounded_channel::<Vec<u8>>();
        let (events, received) = mpsc::unbounded_channel();
        let waiting: Waiting = Arc::default();
        tokio::spawn(async move {
            let mut to = to;
            while let Some(message) = outgoing.recv().await {
                if to.write_all(&message).await.is_err() || to.flush().await.is_err() {
                    break;
                }
            }
        });
        let reading = Arc::clone(&waiting);
        tokio::spawn(async move {
            read(from, &reading, &events).await;
            // Nothing more will answer: it's known before anyone waiting
            // hears so, and they hear it now.
            let left: Vec<_> = {
                let mut calls = lock(&reading);
                calls.closed = true;
                calls.replies.drain().collect()
            };
            for (_, reply) in left {
                let _ = reply.send(Err(CdpError::Closed));
            }
        });
        let cdp = Arc::new(Self {
            out,
            waiting,
            next: AtomicU64::new(1),
        });
        (cdp, received)
    }

    /// Run `method` in `session` (the browser's own when `None`) and wait
    /// for its result until `until`. However the call ends, its place among
    /// the waiting is given back, and a reply that comes later is dropped.
    pub async fn call(
        &self,
        session: Option<&str>,
        method: &str,
        params: Value,
        until: Instant,
    ) -> Result<Value, CdpError> {
        let (reply, answer) = oneshot::channel();
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        {
            let mut calls = lock(&self.waiting);
            if calls.closed {
                return Err(CdpError::Closed);
            }
            calls.replies.insert(id, reply)
        };
        let _place = Place {
            waiting: &self.waiting,
            id,
        };
        if self.out.send(message(id, session, method, params)).is_err() {
            return Err(CdpError::Closed);
        }
        let sent = Instant::now();
        match tokio::time::timeout_at(until, answer).await {
            Ok(answer) => answer.unwrap_or(Err(CdpError::Closed)),
            Err(_) => Err(CdpError::NoReply {
                method: method.to_string(),
                waited: sent.elapsed(),
            }),
        }
    }

    /// Whether Chrome has closed: true from before the first call that
    /// failed for it heard so.
    pub fn closed(&self) -> bool {
        lock(&self.waiting).closed
    }

    /// Run `method` without waiting for its result.
    pub fn send(&self, session: Option<&str>, method: &str, params: Value) {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let _ = self.out.send(message(id, session, method, params));
    }
}

fn message(id: u64, session: Option<&str>, method: &str, params: Value) -> Vec<u8> {
    let mut m = serde_json::Map::new();
    m.insert("id".into(), id.into());
    m.insert("method".into(), method.into());
    m.insert("params".into(), params);
    if let Some(session) = session {
        m.insert("sessionId".into(), session.into());
    }
    let mut bytes = Value::Object(m).to_string().into_bytes();
    bytes.push(0);
    bytes
}

fn lock(waiting: &Waiting) -> std::sync::MutexGuard<'_, Calls> {
    waiting
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Read Chrome's messages until it closes or sends one too large: replies
/// go to whoever waits for them, events out.
async fn read(
    from: impl AsyncRead + Unpin,
    waiting: &Waiting,
    events: &mpsc::UnboundedSender<Event>,
) {
    let mut from = BufReader::new(from);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match (&mut from)
            .take(u64::try_from(MAX_MESSAGE).unwrap_or(u64::MAX))
            .read_until(0, &mut buf)
            .await
        {
            Ok(0) | Err(_) => return,
            Ok(_) if buf.last() != Some(&0) => {
                if buf.len() >= MAX_MESSAGE {
                    tracing::warn!(
                        "the browser sent a message over {MAX_MESSAGE} bytes; closing it"
                    );
                }
                return;
            }
            Ok(_) => {}
        }
        buf.pop();
        let Ok(mut m) = serde_json::from_slice::<Value>(&buf) else {
            continue;
        };
        if let Some(id) = m.get("id").and_then(Value::as_u64) {
            let result = match m.get_mut("error") {
                Some(error) => Err(CdpError::Chrome(
                    error["message"].as_str().unwrap_or("failed").to_string(),
                )),
                None => Ok(m["result"].take()),
            };
            if let Some(reply) = lock(waiting).replies.remove(&id) {
                let _ = reply.send(result);
            }
        } else if let Some(method) = m.get("method").and_then(Value::as_str) {
            let event = Event {
                method: method.to_string(),
                params: m["params"].take(),
                session: m["sessionId"].as_str().map(String::from),
            };
            if events.send(event).is_err() {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use tokio::io::DuplexStream;

    /// A time no test reaches.
    fn later() -> Instant {
        Instant::now() + Duration::from_secs(3600)
    }

    /// A stand-in for Chrome: reads what forged sends, and replies.
    struct Chrome {
        reads: BufReader<DuplexStream>,
        writes: DuplexStream,
    }

    impl Chrome {
        /// A connection to a stand-in.
        fn start() -> (Arc<Cdp>, mpsc::UnboundedReceiver<Event>, Self) {
            let (to_chrome, reads) = tokio::io::duplex(1 << 16);
            let (writes, from_chrome) = tokio::io::duplex(1 << 16);
            let (cdp, events) = Cdp::start(to_chrome, from_chrome);
            let chrome = Self {
                reads: BufReader::new(reads),
                writes,
            };
            (cdp, events, chrome)
        }

        /// The next command forged sent: its id and method.
        async fn next(&mut self) -> (u64, String) {
            let mut sent = Vec::new();
            self.reads.read_until(0, &mut sent).await.unwrap();
            sent.pop();
            let sent: Value = serde_json::from_slice(&sent).unwrap();
            (
                sent["id"].as_u64().unwrap(),
                sent["method"].as_str().unwrap().to_string(),
            )
        }

        async fn reply(&mut self, id: u64, result: Value) {
            let mut back = json!({ "id": id, "result": result })
                .to_string()
                .into_bytes();
            back.push(0);
            self.writes.write_all(&back).await.unwrap();
        }
    }

    /// A call Chrome doesn't answer ends at its time and says which it was
    /// and how long it waited; its place is given back, the reply that
    /// comes after is dropped, and the next call gets its own.
    #[tokio::test(start_paused = true)]
    async fn a_call_without_a_reply_ends_at_its_time_and_the_next_works() {
        let (cdp, mut events, mut chrome) = Chrome::start();
        let limit = Duration::from_secs(30);
        let started = Instant::now();
        let lost = cdp
            .call(None, "Target.createTarget", json!({}), started + limit)
            .await;
        assert_eq!(
            lost,
            Err(CdpError::NoReply {
                method: "Target.createTarget".into(),
                waited: limit,
            })
        );
        assert_eq!(started.elapsed(), limit);
        assert!(lock(&cdp.waiting).replies.is_empty());

        let (late, method) = chrome.next().await;
        assert_eq!(method, "Target.createTarget");
        chrome.reply(late, json!({ "late": true })).await;
        let next = tokio::spawn({
            let cdp = Arc::clone(&cdp);
            async move {
                cdp.call(None, "Browser.getVersion", json!({}), later())
                    .await
            }
        });
        let (id, _) = chrome.next().await;
        chrome.reply(id, json!({ "product": "Chrome" })).await;
        assert_eq!(next.await.unwrap(), Ok(json!({ "product": "Chrome" })));
        assert!(!cdp.closed());
        assert!(lock(&cdp.waiting).replies.is_empty());
        assert!(events.try_recv().is_err(), "the late reply is no event");
    }

    /// A call its caller stops waiting for gives its place back too.
    #[tokio::test(start_paused = true)]
    async fn a_call_given_up_on_gives_its_place_back() {
        let (cdp, _events, _chrome) = Chrome::start();
        let call = cdp.call(None, "Page.navigate", json!({}), later());
        tokio::time::timeout(Duration::from_secs(1), call)
            .await
            .unwrap_err();
        assert!(lock(&cdp.waiting).replies.is_empty());
    }

    #[test]
    fn seconds_are_whole_or_in_tenths() {
        let s = |ms| seconds(Duration::from_millis(ms));
        assert_eq!(
            [s(2000), s(1970), s(300), s(600_000), s(12_340)],
            ["2s", "2s", "0.3s", "600s", "12.3s"]
        );
    }

    #[tokio::test]
    async fn a_reply_finds_its_caller_and_an_event_comes_out() {
        let (to_chrome, mut chrome_reads) = tokio::io::duplex(1 << 16);
        let (mut chrome_writes, from_chrome) = tokio::io::duplex(1 << 16);
        let (cdp, mut events) = Cdp::start(to_chrome, from_chrome);
        let call = tokio::spawn({
            let cdp = Arc::clone(&cdp);
            async move {
                cdp.call(Some("s1"), "Page.navigate", json!({"url": "x"}), later())
                    .await
            }
        });
        let mut sent = vec![0u8; 0];
        while !sent.contains(&0) {
            let mut b = [0u8; 256];
            let n = chrome_reads.read(&mut b).await.unwrap();
            sent.extend(&b[..n]);
        }
        let sent: Value = serde_json::from_slice(&sent[..sent.len() - 1]).unwrap();
        assert_eq!(sent["method"], "Page.navigate");
        assert_eq!(sent["sessionId"], "s1");
        let id = sent["id"].as_u64().unwrap();
        let mut back =
            br#"{"method":"Page.loadEventFired","params":{"t":1},"sessionId":"s1"}"#.to_vec();
        back.push(0);
        back.extend(format!(r#"{{"id":{id},"result":{{"frameId":"f"}}}}"#).into_bytes());
        back.push(0);
        chrome_writes.write_all(&back).await.unwrap();
        assert_eq!(call.await.unwrap().unwrap()["frameId"], "f");
        let event = events.recv().await.unwrap();
        assert_eq!(
            (event.method.as_str(), event.session.as_deref()),
            ("Page.loadEventFired", Some("s1"))
        );
    }

    /// Chrome closing ends every call still waiting, is known by the time
    /// they hear it, and a call after it doesn't wait for a reply that
    /// can't come, though what it sends still goes (spec §11).
    #[tokio::test]
    async fn once_chrome_has_closed_no_call_waits() {
        let (to_chrome, _chrome_reads) = tokio::io::duplex(1 << 16);
        let (chrome_writes, from_chrome) = tokio::io::duplex(1 << 16);
        let (cdp, _events) = Cdp::start(to_chrome, from_chrome);
        let call = || {
            let cdp = Arc::clone(&cdp);
            async move {
                cdp.call(None, "Browser.getVersion", json!({}), later())
                    .await
            }
        };
        let waiting = tokio::spawn(call());
        tokio::task::yield_now().await;
        assert!(!cdp.closed());
        drop(chrome_writes);
        assert_eq!(waiting.await.unwrap(), Err(CdpError::Closed));
        assert!(cdp.closed());
        let after = tokio::time::timeout(std::time::Duration::from_secs(5), call()).await;
        assert_eq!(after, Ok(Err(CdpError::Closed)));
    }

    #[tokio::test]
    async fn chromes_error_is_the_calls() {
        let (to_chrome, mut chrome_reads) = tokio::io::duplex(1 << 16);
        let (mut chrome_writes, from_chrome) = tokio::io::duplex(1 << 16);
        let (cdp, _events) = Cdp::start(to_chrome, from_chrome);
        let call =
            tokio::spawn(async move { cdp.call(None, "Nope.nope", json!({}), later()).await });
        let mut b = [0u8; 256];
        let _ = chrome_reads.read(&mut b).await.unwrap();
        let mut back =
            br#"{"id":1,"error":{"code":-32601,"message":"'Nope.nope' wasn't found"}}"#.to_vec();
        back.push(0);
        chrome_writes.write_all(&back).await.unwrap();
        assert_eq!(
            call.await.unwrap(),
            Err(CdpError::Chrome("'Nope.nope' wasn't found".into()))
        );
    }
}
