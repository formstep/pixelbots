//! A provider for tests and for trying Forge without an API key.

use crate::{ChatRequest, Completion, DeltaSender, LlmError, Provider, Role, Usage};
use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::Duration;

/// One scripted model turn.
#[derive(Debug, Clone)]
pub enum FakeTurn {
    /// Stream these chunks, in order, as the reply.
    Chunks(Vec<String>),
    /// Fail with this error before streaming anything.
    Fail(LlmError),
}

impl FakeTurn {
    pub fn text(s: &str) -> Self {
        Self::Chunks(split_words(s))
    }
}

/// Without a script it echoes: a short reply that names the bot and quotes
/// the last message, streamed word by word with `delay` between words.
#[derive(Debug)]
pub struct FakeProvider {
    script: Mutex<VecDeque<FakeTurn>>,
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
        Self {
            script: Mutex::new(VecDeque::new()),
            delay,
        }
    }

    pub fn scripted(turns: impl IntoIterator<Item = FakeTurn>, delay: Duration) -> Self {
        Self {
            script: Mutex::new(turns.into_iter().collect()),
            delay,
        }
    }

    fn echo_reply(req: &ChatRequest) -> String {
        let who = req
            .messages
            .iter()
            .find(|m| m.role == Role::System)
            .and_then(|m| m.content.lines().find_map(|l| l.strip_prefix("You are ")))
            .and_then(|rest| rest.split([',', '.']).next())
            .unwrap_or("a bot");
        let last = req
            .messages
            .iter()
            .rev()
            .find(|m| m.role == Role::User)
            .map(|m| m.content.lines().last().unwrap_or_default().to_string())
            .unwrap_or_default();
        let quoted: String = last.chars().take(120).collect();
        format!(
            "Hi, I'm {who} (fake provider, no model was called). You said: \"{quoted}\". \
             Set provider = \"xai\" in forge.toml and add an API key to talk to Grok."
        )
    }
}

#[async_trait::async_trait]
impl Provider for FakeProvider {
    fn name(&self) -> &'static str {
        "fake"
    }

    async fn stream(&self, req: ChatRequest, deltas: DeltaSender) -> Result<Completion, LlmError> {
        let turn = self.script.lock().expect("fake script lock").pop_front();
        let chunks = match turn {
            Some(FakeTurn::Fail(e)) => return Err(e),
            Some(FakeTurn::Chunks(c)) => c,
            None => split_words(&Self::echo_reply(&req)),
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
                output_tokens: text.len() as u64 / 4 + 1,
            },
            text,
            finish_reason: Some("stop".into()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ChatMessage;

    fn req() -> ChatRequest {
        ChatRequest {
            model: "fake".into(),
            messages: vec![
                ChatMessage::system("You are QA, a bot in the factory \"acme\".\nBe brief."),
                ChatMessage::user("you: run the tests"),
            ],
            temperature: None,
            max_output_tokens: None,
        }
    }

    #[tokio::test]
    async fn echoes_and_streams() {
        let p = FakeProvider::echo(Duration::ZERO);
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let done = p.stream(req(), tx).await.unwrap();
        assert!(
            done.text.starts_with("Hi, I'm QA (fake provider"),
            "{}",
            done.text
        );
        assert!(done.text.contains("You said: \"you: run the tests\""));
        let mut streamed = String::new();
        while let Ok(d) = rx.try_recv() {
            streamed.push_str(&d);
        }
        assert_eq!(streamed, done.text);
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
        assert!(
            p.stream(req(), tx)
                .await
                .unwrap()
                .text
                .starts_with("Hi, I'm QA")
        );
    }
}
