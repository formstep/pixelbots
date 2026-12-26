//! What a run's Claude Code session starts or resumes with: its folder,
//! the system prompt and transcript it was seeded with, and, resumed, a
//! note with what came of the calls it may have lost. Not how the session
//! is driven (`session.rs`).

use crate::runs::agent::Agent;
use forge_core::conversation::{ChatMessage, Role, ToolCall};
use std::path::PathBuf;

impl Agent {
    /// The run's own folder for its session: empty but for the session's
    /// config, and the same each time, as `--resume` needs.
    pub(super) fn session_dir(&self) -> PathBuf {
        self.daemon.cfg.data_dir.join("sessions").join(&self.run.id)
    }

    /// The system prompt the run started with: the first message of its
    /// journal.
    pub(super) fn system_prompt(&self) -> String {
        self.conversation
            .iter()
            .find(|m| m.role == Role::System)
            .map(|m| m.content.clone())
            .unwrap_or_default()
    }

    /// The results a stopped session may not have kept, as lines of a
    /// resume note, in order: those of the calls of the last model message
    /// that made calls, and any results after them. Claude Code keeps a
    /// result once the model goes on to a new message; before that, a
    /// stopped session may have lost it (it then says only that the call
    /// was cut off). What the model says meanwhile doesn't count: it may
    /// speak while a call waits for you. Repeating a result is harmless.
    pub(super) fn unseen_results(&self) -> Vec<String> {
        let calls = |m: &ChatMessage| m.role == Role::Assistant && !m.tool_calls.is_empty();
        let Some(last) = self.conversation.iter().rposition(calls) else {
            return Vec::new();
        };
        let message = self.conversation[last]
            .tool_calls
            .last()
            .and_then(|c| c.message.clone());
        let from = match message {
            Some(message) => self
                .conversation
                .iter()
                .position(|m| {
                    calls(m)
                        && m.tool_calls
                            .iter()
                            .any(|c| c.message.as_ref() == Some(&message))
                })
                .unwrap_or(last),
            None => last,
        };
        let made = &self.conversation[from..];
        made.iter()
            .filter(|m| m.role == Role::Tool)
            .filter_map(|result| {
                let call = made
                    .iter()
                    .flat_map(|m| &m.tool_calls)
                    .find(|c| Some(&c.id) == result.tool_call_id.as_ref())?;
                Some(missed_line(call, &result.content))
            })
            .collect()
    }

    /// A new session's message: the chat's recent conversation the run
    /// was seeded with, as a transcript.
    pub(super) fn seed_message(&self) -> String {
        self.conversation
            .iter()
            .filter(|m| m.role != Role::System)
            .map(|m| match m.role {
                Role::Assistant => format!("{} (you, earlier): {}", self.run.bot, m.content),
                _ => m.content.clone(),
            })
            .collect::<Vec<_>>()
            .join("\n\n")
    }
}

/// What a resumed session is told first.
pub(super) fn resume_note(missed: &[String]) -> String {
    let mut note = String::from(
        "Forge paused this session (to ask a question, at a budget, or because it was \
         stopped) and now goes on with it.",
    );
    if !missed.is_empty() {
        note.push_str(" Here is what came of your last calls, in case the session lost it:\n");
        note.push_str(&missed.join("\n"));
    }
    note
}

/// One call's line in a resume note.
fn missed_line(call: &ToolCall, result: &str) -> String {
    let args: String = call.arguments.chars().take(300).collect();
    format!("- `{}` {args}:\n{result}", call.name)
}
