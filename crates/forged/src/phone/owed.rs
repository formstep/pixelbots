//! What one phone is still owed (docs/spec-relay.md §5.4, §5.7): the calls
//! being worked on, and the lines that wait to be sent, within its limits.
//!
//! A line is given out only once the one before is gone, so whoever sends it
//! can ask at the last moment whether the phone may still have it.

use super::reads::{Answer, Reading};
use forge_phone::{Error, LINE, WAITING};
use forge_proto::{Response, RpcError, code};
use std::collections::VecDeque;
use std::future::poll_fn;
use std::io;
use std::task::Poll;

/// Requests of a phone that may be without an answer. It's asked for no
/// other line until one has gone out.
pub(super) const OPEN: usize = 16;

#[derive(Default)]
pub(super) struct Owed {
    calls: Vec<Call>,
    lines: VecDeque<Line>,
    /// The line that was given out last, until the next is asked for.
    going: Option<Kind>,
    /// Of `lines` and the one that's going.
    bytes: usize,
}

struct Call {
    id: u64,
    answer: Reading,
}

struct Line {
    text: String,
    kind: Kind,
}

#[derive(Debug, Clone, Copy)]
struct Kind {
    length: usize,
    is_answer: bool,
}

impl Owed {
    /// The call `id` is being worked on.
    pub(super) fn call(&mut self, id: u64, answer: Reading) {
        self.calls.push(Call { id, answer });
    }

    /// Work on the calls until one is done, and give what it came to.
    /// Dropped before, it loses nothing.
    pub(super) async fn done(&mut self) -> (u64, Result<Answer, RpcError>) {
        poll_fn(|cx| {
            let calls = self.calls.iter_mut().enumerate();
            let mut done = calls.filter_map(|(at, call)| match call.answer.as_mut().poll(cx) {
                Poll::Ready(answer) => Some((at, answer)),
                Poll::Pending => None,
            });
            let Some((at, answer)) = done.next() else {
                return Poll::Pending;
            };
            drop(done);
            Poll::Ready((self.calls.remove(at).id, answer))
        })
        .await
    }

    /// Owe the phone `answer`, or why it can't have one that long.
    pub(super) fn answer(&mut self, answer: &Response) -> Result<(), Error> {
        let text = whole(answer).unwrap_or_else(|| {
            let why = "the answer is too long for a phone; ask for less";
            let why = Response::err(answer.id, RpcError::new(code::INVALID_PARAMS, why));
            whole(&why).expect("it's short")
        });
        self.line(text, true)
    }

    pub(super) fn event(&mut self, line: String) -> Result<(), Error> {
        self.line(line, false)
    }

    fn line(&mut self, text: String, is_answer: bool) -> Result<(), Error> {
        let length = text.len();
        if self.bytes + length > WAITING {
            return Err(Error::Full);
        }
        self.bytes += length;
        let kind = Kind { length, is_answer };
        self.lines.push_back(Line { text, kind });
        Ok(())
    }

    /// The line to send now. The one before is gone.
    pub(super) fn next(&mut self) -> Option<String> {
        if let Some(gone) = self.going.take() {
            self.bytes -= gone.length;
        }
        let line = self.lines.pop_front()?;
        self.going = Some(line.kind);
        Some(line.text)
    }

    /// Whether another request may be taken.
    pub(super) fn has_room(&self) -> bool {
        let lines = self.lines.iter().map(|line| &line.kind);
        let answers = lines.chain(&self.going).filter(|line| line.is_answer);
        self.calls.len() + answers.count() < OPEN
    }

    /// Whether every line is gone.
    pub(super) fn is_sent(&self) -> bool {
        self.lines.is_empty() && self.going.is_none()
    }
}

/// `answer` as one line. `None` if it's longer than a phone takes: no more
/// than that is ever written.
fn whole(answer: &Response) -> Option<String> {
    let mut line = UpToALine(Vec::new());
    serde_json::to_writer(&mut line, answer).ok()?;
    Some(String::from_utf8(line.0).expect("JSON is text"))
}

struct UpToALine(Vec<u8>);

impl io::Write for UpToALine {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.0.len() + buf.len() > LINE {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        self.0.extend(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    use std::future::{pending, ready};

    /// An answer whose line has `length` bytes.
    fn answer(length: usize) -> Response {
        let around = whole(&Response::ok(1, "")).unwrap().len();
        Response::ok(1, "x".repeat(length - around))
    }

    fn next(owed: &mut Owed) -> Value {
        serde_json::from_str(&owed.next().expect("a line")).unwrap()
    }

    #[test]
    fn an_answer_over_6_mib_is_refused_in_its_place() {
        let mut owed = Owed::default();
        owed.answer(&answer(LINE)).unwrap();
        owed.answer(&answer(LINE + 1)).unwrap();
        assert_eq!(owed.next().map(|line| line.len()), Some(LINE));
        let why = json!({ "jsonrpc": "2.0", "id": 1, "error": { "code": code::INVALID_PARAMS,
            "message": "the answer is too long for a phone; ask for less" } });
        assert_eq!(next(&mut owed), why);
    }

    /// The one that's going counts until it's gone.
    #[test]
    fn no_more_than_16_mib_wait() {
        let mut owed = Owed::default();
        for length in [LINE, LINE, WAITING - 2 * LINE] {
            owed.answer(&answer(length)).unwrap();
        }
        assert_eq!(owed.event("x".into()), Err(Error::Full));
        owed.next().unwrap();
        assert_eq!(owed.answer(&answer(100)), Err(Error::Full), "it's going");
        owed.next().unwrap();
        owed.answer(&answer(100)).unwrap();
    }

    #[tokio::test]
    async fn a_request_is_open_until_its_answer_is_gone() {
        let mut owed = Owed::default();
        for id in 1..OPEN as u64 {
            owed.call(id, Box::pin(pending()));
        }
        assert!(owed.has_room());
        owed.call(16, Box::pin(ready(Ok(json!("done").into()))));
        assert!(!owed.has_room());
        let (id, done) = owed.done().await;
        assert_eq!((id, done.ok().unwrap().result), (16, json!("done")));
        owed.answer(&answer(100)).unwrap();
        assert!(!owed.has_room(), "it waits");
        owed.event("an event".into()).unwrap();
        owed.next().unwrap();
        assert!(!owed.has_room(), "it's going");
        assert_eq!(owed.next().as_deref(), Some("an event"));
        assert!(owed.has_room(), "an event is no answer");
        assert!(!owed.is_sent());
        assert_eq!(owed.next(), None);
        assert!(owed.is_sent());
    }
}
