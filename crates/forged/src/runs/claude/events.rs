//! What a run's session tells while it runs, read from the lines Claude
//! Code writes, in Forge's own words.
//!
//! Not what a session may have: its first event is [`Has`]'s to read and to
//! check, and a run takes no call from a session that wasn't checked.

use super::Has;
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};

/// The events in a session's output, a line each.
#[derive(Debug)]
pub(super) struct Events<R> {
    output: BufReader<R>,
    /// The line being read. Kept here, so a wait for the next event that's
    /// given up in the middle of a line loses none of it.
    line: Vec<u8>,
}

impl<R: AsyncRead + Unpin> Events<R> {
    pub(super) fn of(output: R) -> Self {
        Self {
            output: BufReader::new(output),
            line: Vec::new(),
        }
    }

    /// The next event; `None` when the output ends. Lines Forge doesn't
    /// use are passed over, one that isn't UTF-8 among them: its bytes
    /// that aren't are replaced, and it's read like any other.
    pub(super) async fn next(&mut self) -> Option<Event> {
        loop {
            let read = self.output.read_until(b'\n', &mut self.line).await.ok()?;
            if read == 0 && self.line.is_empty() {
                return None;
            }
            let event = parse(&String::from_utf8_lossy(&self.line));
            self.line.clear();
            if event.is_some() {
                return event;
            }
        }
    }
}

/// Tokens a model turn used, as Claude Code reports them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Usage {
    /// Input the model read afresh, what it then kept in its cache too: what
    /// a budget counts, with the output.
    pub input: u64,
    /// Input it read back from its cache: most of a long run, as each turn
    /// reads all before it again, and not in `input`.
    pub cached: u64,
    pub output: u64,
}

impl Usage {
    /// Each count at its highest of the two: a message's usage only grows
    /// as Claude Code reports more of it.
    pub fn most(self, other: Self) -> Self {
        Self {
            input: self.input.max(other.input),
            cached: self.cached.max(other.cached),
            output: self.output.max(other.output),
        }
    }
}

fn usage(v: &Value) -> Usage {
    let n = |key: &str| v[key].as_u64().unwrap_or(0);
    Usage {
        input: n("input_tokens") + n("cache_creation_input_tokens"),
        cached: n("cache_read_input_tokens"),
        output: n("output_tokens"),
    }
}

/// What a session reports, as far as Forge needs it.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// The session's first event: what it has.
    Init(Has),
    Isolated,
    /// Streamed text.
    Delta(String),
    /// A model message's usage so far: when it starts (with its id) and
    /// when it ends (the message then streaming). Its other events report
    /// only part of its output tokens.
    Spent {
        id: Option<String>,
        usage: Usage,
    },
    /// A model message, or part of one (`id` is the message's): its text,
    /// its usage so far, and the calls it makes (each tool's name, as
    /// [`super::tool`] has it, and input).
    Message {
        id: String,
        text: String,
        usage: Usage,
        calls: Vec<(String, Value)>,
    },
    /// Claude Code has no login, or one that isn't good any more.
    LoginRefused,
    /// The subscription's limit: `rejected` when it's reached, with when
    /// it resets (seconds since the epoch).
    Limit {
        rejected: bool,
        resets_at: Option<i64>,
    },
    /// The session's end: whether it succeeded, and its last words.
    Done {
        ok: bool,
        text: String,
    },
}

/// Read one line of the event stream; lines Forge doesn't use are `None`.
fn parse(line: &str) -> Option<Event> {
    let v: Value = serde_json::from_str(line).ok()?;
    match v["type"].as_str()? {
        "system" => Has::said(&v).map(Event::Init),
        "stream_event" => {
            let event = &v["event"];
            match event["type"].as_str()? {
                "content_block_delta" if event["delta"]["type"] == "text_delta" => {
                    let text = event["delta"]["text"].as_str().unwrap_or_default();
                    Some(Event::Delta(text.to_string()))
                }
                "message_start" => Some(Event::Spent {
                    id: event["message"]["id"].as_str().map(String::from),
                    usage: usage(&event["message"]["usage"]),
                }),
                "message_delta" => Some(Event::Spent {
                    id: None,
                    usage: usage(&event["usage"]),
                }),
                _ => None,
            }
        }
        // Claude Code's own words where the model's would be: the bot didn't
        // say them. The limit has an event of its own.
        "assistant" if v["error"] == "authentication_failed" => Some(Event::LoginRefused),
        "assistant" if v["error"] == "rate_limit" => None,
        "assistant" => {
            let message = &v["message"];
            let text = message["content"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|b| b["type"] == "text")
                .filter_map(|b| b["text"].as_str())
                .collect::<Vec<_>>()
                .join("");
            let calls = message["content"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|b| b["type"] == "tool_use")
                .map(|b| {
                    let name = b["name"].as_str().unwrap_or_default().to_string();
                    (name, b["input"].clone())
                })
                .collect();
            Some(Event::Message {
                id: message["id"].as_str().unwrap_or_default().to_string(),
                text,
                usage: usage(&message["usage"]),
                calls,
            })
        }
        "rate_limit_event" => {
            let info = &v["rate_limit_info"];
            Some(Event::Limit {
                rejected: info["status"] == "rejected",
                resets_at: info["resetsAt"].as_i64(),
            })
        }
        "result" => Some(Event::Done {
            ok: v["is_error"] == false && v["subtype"] == "success",
            text: v["result"].as_str().unwrap_or_default().to_string(),
        }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::AsyncWriteExt;

    #[test]
    fn what_claude_code_says_in_the_models_place_isnt_the_bots() {
        let says = |error: &str| {
            let line = r#"{"type":"assistant","error":"ERROR","message":{"id":"m1",
                "model":"<synthetic>","content":[{"type":"text","text":"Please run /login"}]}}"#;
            parse(&line.replace('\n', "").replace("ERROR", error))
        };
        assert_eq!(says("authentication_failed"), Some(Event::LoginRefused));
        assert_eq!(says("rate_limit"), None);
        let other = says("server_error");
        assert!(matches!(other, Some(Event::Message { .. })), "{other:?}");
    }

    #[test]
    fn reads_what_claude_code_reports() {
        let init = r#"{"type":"system","subtype":"init","tools":["mcp__forge__echo"],
            "mcp_servers":[{"name":"forge","status":"connected"}],"apiKeySource":"none",
            "plugins":[{"name":"t","path":"builtin","source":"t@builtin"}]}"#;
        assert_eq!(
            parse(&init.replace('\n', "")),
            Some(Event::Init(Has {
                tools: Some(vec!["mcp__forge__echo".into()]),
                servers: Some(vec![("forge".into(), "connected".into())]),
                plugins: Some(vec![("t@builtin".into(), "builtin".into())]),
                api_key_source: "none".into(),
            }))
        );
        assert_eq!(parse(r#"{"type":"system","subtype":"status"}"#), None);
        let message = r#"{"type":"assistant","message":{"id":"m1","content":[
            {"type":"text","text":"Hi"},{"type":"tool_use","id":"t","name":"x","input":{}}],
            "usage":{"input_tokens":2,"cache_creation_input_tokens":10,
            "cache_read_input_tokens":100,"output_tokens":5}}}"#;
        assert_eq!(
            parse(&message.replace('\n', "")),
            Some(Event::Message {
                id: "m1".into(),
                text: "Hi".into(),
                usage: Usage {
                    input: 12,
                    cached: 100,
                    output: 5
                },
                calls: vec![("x".into(), serde_json::json!({}))],
            })
        );
        // As Claude Code 2.1.326 reports a message: in full only at its end.
        let start = r#"{"type":"stream_event","event":{"type":"message_start","message":{"id":"m1","usage":{"input_tokens":2,"cache_creation_input_tokens":2946,"cache_read_input_tokens":649,"output_tokens":8}}}}"#;
        let end = r#"{"type":"stream_event","event":{"type":"message_delta","usage":{"input_tokens":2,"cache_creation_input_tokens":2946,"cache_read_input_tokens":649,"output_tokens":95}}}"#;
        let spent = |id: Option<&str>, output| Event::Spent {
            id: id.map(String::from),
            usage: Usage {
                input: 2948,
                cached: 649,
                output,
            },
        };
        assert_eq!(parse(start), Some(spent(Some("m1"), 8)));
        assert_eq!(parse(end), Some(spent(None, 95)));
        let limit = r#"{"type":"rate_limit_event","rate_limit_info":{"status":"rejected","resetsAt":1797350400}}"#;
        assert_eq!(
            parse(limit),
            Some(Event::Limit {
                rejected: true,
                resets_at: Some(1_797_350_400)
            })
        );
        let done = r#"{"type":"result","subtype":"success","is_error":false,"result":"ok"}"#;
        assert_eq!(
            parse(done),
            Some(Event::Done {
                ok: true,
                text: "ok".into()
            })
        );
        let failed =
            r#"{"type":"result","subtype":"error_during_execution","is_error":true,"result":"x"}"#;
        assert!(matches!(parse(failed), Some(Event::Done { ok: false, .. })));
        assert_eq!(parse(r#"{"type":"user"}"#), None);
        assert_eq!(parse("not json"), None);
    }

    const DONE: &[u8] = br#"{"type":"result","subtype":"success","is_error":false,"result":"ok"}"#;

    fn done() -> Event {
        Event::Done {
            ok: true,
            text: "ok".into(),
        }
    }

    /// A line that isn't UTF-8 is a line Forge doesn't use, like any other
    /// it can't read: the session's output goes on after it. Taken as the
    /// output's end, the run would fail with its session still working.
    #[tokio::test]
    async fn a_line_that_isnt_utf8_doesnt_end_the_sessions_output() {
        let output = [b"\xff\xfe not text\n", DONE, b"\n"].concat();
        let mut events = Events::of(output.as_slice());
        assert_eq!(events.next().await, Some(done()));
        assert_eq!(events.next().await, None);
    }

    /// A byte that isn't UTF-8 inside an event doesn't lose the event: the
    /// byte is replaced, and the rest is read.
    #[tokio::test]
    async fn an_event_with_a_byte_that_isnt_utf8_is_still_read() {
        let output = [
            &br#"{"type":"result","subtype":"success","is_error":false,"result":"o"#[..],
            b"\xffk\"}\n",
        ]
        .concat();
        let mut events = Events::of(output.as_slice());
        let read = events.next().await;
        let Some(Event::Done { ok: true, text }) = read else {
            panic!("{read:?}");
        };
        assert_eq!(text, "o\u{fffd}k");
    }

    /// The run stops waiting for the next event in the middle of a line
    /// (a call it holds comes first) and waits again: no part of the line
    /// is lost.
    #[tokio::test]
    async fn a_line_read_in_two_waits_is_read_whole() {
        use std::pin::pin;
        use std::task::{Context, Poll, Waker};
        let (mut session, output) = tokio::io::duplex(1024);
        let mut events = Events::of(output);
        let (first, rest) = DONE.split_at(20);
        session.write_all(first).await.expect("written");
        let waited = pin!(events.next()).poll(&mut Context::from_waker(Waker::noop()));
        assert_eq!(waited, Poll::Pending, "the line isn't whole yet");
        session.write_all(rest).await.expect("written");
        session.write_all(b"\n").await.expect("written");
        drop(session);
        assert_eq!(events.next().await, Some(done()));
    }

    /// Output that ends without a newline still gives its last event.
    #[tokio::test]
    async fn the_last_line_needs_no_newline() {
        let mut events = Events::of(DONE);
        assert_eq!(events.next().await, Some(done()));
        assert_eq!(events.next().await, None);
    }
}
