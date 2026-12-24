//! The fake model: for tests, and for trying Forge without a model.

use crate::{
    ChatMessage, ChatRequest, Completion, DeltaSender, LlmError, Provider, Role, ToolCall, Usage,
};
use serde_json::Value;
use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;
use std::time::Duration;

/// One scripted model turn.
#[derive(Debug, Clone)]
pub enum FakeTurn {
    /// Stream these chunks, in order, then ask for these tool calls (none
    /// means the turn is the final answer).
    Reply {
        chunks: Vec<String>,
        tool_calls: Vec<ToolCall>,
    },
    /// Fail with this error before streaming anything.
    Fail(LlmError),
}

impl FakeTurn {
    /// A final answer, streamed word by word.
    pub fn text(s: &str) -> Self {
        Self::Reply {
            chunks: split_words(s),
            tool_calls: Vec::new(),
        }
    }

    /// A turn that says `s` and calls one tool with JSON `arguments`.
    pub fn call(s: &str, tool: &str, arguments: &Value) -> Self {
        Self::calls(s, &[(tool, arguments)])
    }

    /// A turn that says `s` and calls several tools.
    pub fn calls(s: &str, tools: &[(&str, &Value)]) -> Self {
        Self::Reply {
            chunks: split_words(s),
            tool_calls: tools
                .iter()
                .enumerate()
                .map(|(n, (name, args))| ToolCall {
                    id: format!("call_{}_{n}", next_call_id()),
                    name: (*name).to_string(),
                    arguments: args.to_string(),
                    message: None,
                })
                .collect(),
        }
    }
}

/// A short id unique within the process, so scripted calls never collide.
fn next_call_id() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// Without a script it echoes: a short reply that names the bot and quotes
/// the last line of the last message, without its author, streamed word by
/// word with `delay` between words.
///
/// Like a real API it refuses a conversation in which a tool call has no
/// result, and it keeps every request it was sent for tests to look at.
#[derive(Debug)]
pub struct FakeProvider {
    script: Mutex<VecDeque<FakeTurn>>,
    /// Turns only one bot plays, by its name, before the script's: bots
    /// that run at once take the script's in any order.
    by_bot: Mutex<HashMap<String, VecDeque<FakeTurn>>>,
    requests: Mutex<Vec<ChatRequest>>,
    delay: Duration,
}

fn split_words(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for c in s.chars() {
        cur.push(c);
        if c == ' ' {
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

impl FakeProvider {
    pub fn echo(delay: Duration) -> Self {
        Self::scripted([], delay)
    }

    pub fn scripted(turns: impl IntoIterator<Item = FakeTurn>, delay: Duration) -> Self {
        Self {
            script: Mutex::new(turns.into_iter().collect()),
            by_bot: Mutex::default(),
            requests: Mutex::new(Vec::new()),
            delay,
        }
    }

    /// Every request sent so far, oldest first.
    pub fn requests(&self) -> Vec<ChatRequest> {
        self.requests.lock().expect("fake requests lock").clone()
    }

    /// Add turns to the end of the script.
    pub fn push(&self, turns: impl IntoIterator<Item = FakeTurn>) {
        self.script.lock().expect("fake script lock").extend(turns);
    }

    /// Add turns that only the bot named `bot` plays (its display name, as
    /// its instructions open with it), before any of the script's.
    pub fn push_for(&self, bot: &str, turns: impl IntoIterator<Item = FakeTurn>) {
        let mut by_bot = self.by_bot.lock().expect("fake script lock");
        by_bot.entry(bot.to_string()).or_default().extend(turns);
    }

    /// Scripted turns not played yet, but for those of one bot.
    pub fn remaining(&self) -> usize {
        self.script.lock().expect("fake script lock").len()
    }

    fn next_turn(&self, req: &ChatRequest) -> Option<FakeTurn> {
        let own = bot_asking(req).and_then(|bot| {
            let mut by_bot = self.by_bot.lock().expect("fake script lock");
            by_bot.get_mut(bot)?.pop_front()
        });
        own.or_else(|| self.script.lock().expect("fake script lock").pop_front())
    }

    fn echo_reply(req: &ChatRequest) -> String {
        let who = bot_asking(req).unwrap_or("a bot");
        let last = req
            .messages
            .iter()
            .rev()
            .find(|m| m.role == Role::User)
            .and_then(|m| without_author(&m.content).lines().last())
            .unwrap_or_default();
        let quoted: String = last.chars().take(120).collect();
        format!(
            "Hi, I'm {who} (fake model, no model was called). You said: \"{quoted}\". \
             Start forged without FORGE_CLAUDE, with Claude Code installed and logged in, to \
             talk to Claude."
        )
    }
}

/// The name of the bot whose request it is, as its instructions open with.
fn bot_asking(req: &ChatRequest) -> Option<&str> {
    let system = req.messages.iter().find(|m| m.role == Role::System)?;
    let mut lines = system.content.lines();
    let rest = lines.find_map(|l| l.strip_prefix("You are "))?;
    rest.split([',', '.']).next()
}

/// A transcript message without the `author: ` or `author (shell):`
/// prefix forged puts before each one's text. A message that doesn't start
/// with such a prefix, like forged's own notes, is kept whole.
fn without_author(content: &str) -> &str {
    let Some((author, words)) = content.split_once(':') else {
        return content;
    };
    let name = author.strip_suffix(" (shell)").unwrap_or(author);
    let is_author = !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.'));
    if is_author {
        words.trim_start()
    } else {
        content
    }
}

/// What OpenAI-style APIs require: every tool call is answered by a tool
/// message with its id, right after the turn that made it, and tool messages
/// answer nothing else.
fn check_tool_results(messages: &[ChatMessage]) -> Result<(), String> {
    let mut open: Vec<&str> = Vec::new();
    for m in messages {
        if m.role == Role::Tool {
            let id = m.tool_call_id.as_deref().unwrap_or_default();
            let Some(i) = open.iter().position(|o| *o == id) else {
                return Err(format!(
                    "invalid request: tool result `{id}` answers no call"
                ));
            };
            open.remove(i);
            continue;
        }
        if let Some(id) = open.first() {
            return Err(format!("invalid request: tool call `{id}` has no result"));
        }
        open = m.tool_calls.iter().map(|c| c.id.as_str()).collect();
    }
    match open.first() {
        Some(id) => Err(format!("invalid request: tool call `{id}` has no result")),
        None => Ok(()),
    }
}

#[async_trait::async_trait]
impl Provider for FakeProvider {
    fn name(&self) -> &'static str {
        "fake"
    }

    async fn stream(&self, req: ChatRequest, deltas: DeltaSender) -> Result<Completion, LlmError> {
        self.requests
            .lock()
            .expect("fake requests lock")
            .push(req.clone());
        check_tool_results(&req.messages).map_err(LlmError::Provider)?;
        let (chunks, tool_calls) = match self.next_turn(&req) {
            Some(FakeTurn::Fail(e)) => return Err(e),
            Some(FakeTurn::Reply { chunks, tool_calls }) => (chunks, tool_calls),
            None => (split_words(&Self::echo_reply(&req)), Vec::new()),
        };
        let mut text = String::new();
        for chunk in chunks {
            if !self.delay.is_zero() {
                tokio::time::sleep(self.delay).await;
            }
            text.push_str(&chunk);
            let _ = deltas.send(chunk);
        }
        let input_tokens = req
            .messages
            .iter()
            .map(|m| m.content.len() as u64 / 4 + 1)
            .sum();
        Ok(Completion {
            usage: Usage {
                input_tokens,
                cached_tokens: 0,
                output_tokens: text.len() as u64 / 4 + 1,
            },
            text,
            finish_reason: Some(
                if tool_calls.is_empty() {
                    "stop"
                } else {
                    "tool_calls"
                }
                .into(),
            ),
            tool_calls,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req() -> ChatRequest {
        ChatRequest {
            model: "fake".into(),
            messages: vec![
                ChatMessage::system("You are QA, a bot in the factory \"acme\".\nBe brief."),
                ChatMessage::user("you: run the tests"),
            ],
            tools: Vec::new(),
        }
    }

    #[tokio::test]
    async fn echoes_and_streams() {
        let p = FakeProvider::echo(Duration::ZERO);
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let done = p.stream(req(), tx).await.unwrap();
        assert!(
            done.text.starts_with("Hi, I'm QA (fake model"),
            "{}",
            done.text
        );
        assert!(
            done.text.contains("You said: \"run the tests\""),
            "{}",
            done.text
        );
        let mut streamed = String::new();
        while let Ok(d) = rx.try_recv() {
            streamed.push_str(&d);
        }
        assert_eq!(streamed, done.text);
    }

    #[test]
    fn quotes_the_words_without_the_author() {
        let said = |content: &str| {
            let mut r = req();
            r.messages[1] = ChatMessage::user(content);
            FakeProvider::echo_reply(&r)
        };
        assert!(said("domain-expert: a: b").contains("You said: \"a: b\""));
        assert!(said("you (shell):\nok").contains("You said: \"ok\""));
        assert!(said("you: first\nlast: line").contains("You said: \"last: line\""));
        assert!(said("Note this: x").contains("You said: \"Note this: x\""));
        assert!(said("no prefix").contains("You said: \"no prefix\""));
    }

    #[tokio::test]
    async fn follows_a_script() {
        let p = FakeProvider::scripted(
            [
                FakeTurn::Fail(LlmError::Network("down".into())),
                FakeTurn::text("ok then"),
            ],
            Duration::ZERO,
        );
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        assert!(matches!(
            p.stream(req(), tx.clone()).await,
            Err(LlmError::Network(_))
        ));
        assert_eq!(p.stream(req(), tx.clone()).await.unwrap().text, "ok then");
        p.push([FakeTurn::call(
            "running",
            "run_command",
            &serde_json::json!({"command": "cargo test"}),
        )]);
        let c = p.stream(req(), tx.clone()).await.unwrap();
        assert_eq!(c.tool_calls[0].name, "run_command");
        assert_eq!(c.tool_calls[0].arguments, "{\"command\":\"cargo test\"}");
        assert_eq!(c.finish_reason.as_deref(), Some("tool_calls"));
        assert!(
            p.stream(req(), tx)
                .await
                .unwrap()
                .text
                .starts_with("Hi, I'm QA")
        );
    }

    #[tokio::test]
    async fn a_bot_plays_its_own_turns_before_the_scripts() {
        let p = FakeProvider::scripted([FakeTurn::text("anyone's")], Duration::ZERO);
        p.push_for("QA", [FakeTurn::text("qa's")]);
        p.push_for("Lead", [FakeTurn::text("lead's")]);
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        assert_eq!(p.stream(req(), tx.clone()).await.unwrap().text, "qa's");
        assert_eq!(p.stream(req(), tx).await.unwrap().text, "anyone's");
    }

    #[tokio::test]
    async fn refuses_tool_calls_without_results_and_keeps_requests() {
        let p = FakeProvider::scripted([FakeTurn::text("a"), FakeTurn::text("b")], Duration::ZERO);
        let call = ToolCall {
            id: "c1".into(),
            name: "read_file".into(),
            arguments: "{}".into(),
            message: None,
        };
        let mut unanswered = req();
        unanswered
            .messages
            .push(ChatMessage::assistant_calling("", vec![call.clone()]));
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        let err = p.stream(unanswered.clone(), tx.clone()).await.unwrap_err();
        assert!(
            err.to_string().contains("tool call `c1` has no result"),
            "{err}"
        );

        let mut stray = req();
        stray.messages.push(ChatMessage::tool_result("c9", "x"));
        let err = p.stream(stray, tx.clone()).await.unwrap_err();
        assert!(err.to_string().contains("`c9` answers no call"), "{err}");

        let mut answered = unanswered;
        answered
            .messages
            .push(ChatMessage::tool_result("c1", "fn a() {}"));
        answered.messages.push(ChatMessage::user("you: thanks"));
        assert_eq!(p.stream(answered, tx).await.unwrap().text, "a");
        assert_eq!(p.requests().len(), 3);
        assert_eq!(p.remaining(), 1, "refused requests use no turn");
    }
}
