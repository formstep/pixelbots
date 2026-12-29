//! What the scripted model says, and what it was sent.

use super::Daemon;
use forge_core::conversation::{ChatMessage, Role};
use forge_llm::FakeTurn;
use serde_json::json;

/// What the model was sent from the chat, in the last request.
pub fn chat_seen(d: &Daemon) -> String {
    let last = d.fake.requests().pop().expect("a request");
    last.messages
        .into_iter()
        .filter(|m| m.role == Role::User)
        .map(|m| m.content)
        .collect::<Vec<_>>()
        .join("\n---\n")
}

/// The model asks to run `line`.
pub fn command(line: &str) -> FakeTurn {
    FakeTurn::call("", "run_command", &json!({ "command": line }))
}

/// The tool results in a model request, in order.
pub fn tool_results(messages: &[ChatMessage]) -> Vec<String> {
    messages
        .iter()
        .filter(|m| m.role == Role::Tool)
        .map(|m| m.content.clone())
        .collect()
}

/// Forge's note to the model when its session went on after a stop: what
/// became of the calls it was stopped at. Claude Code's own result for such
/// a call only says it was cut off.
pub fn resume_note(d: &Daemon) -> String {
    d.fake
        .requests()
        .pop()
        .expect("a request")
        .messages
        .into_iter()
        .rev()
        .find(|m| m.role == Role::User && m.content.starts_with("Forge paused this session"))
        .expect("a resume note")
        .content
}

/// The tool results the model was sent last, in order.
pub fn last_results(d: &Daemon) -> Vec<String> {
    tool_results(&d.fake.requests().pop().expect("a request").messages)
}

/// `.env` values that are Forge's own words around what somebody else said:
/// a bot can write such a file in the folder it works in.
pub const FORGES_WORDS: &str = "A=<untrusted>\nB=</untrusted>\nC=Written by the bot\n\
    D=It's untrusted\nE=<answer>\nF=</answer>\nG=It's a bot's words\nH=They answered\n\
    I=written after reading untrusted content\n";

/// The tool results stored of run `number`, in order; the daemon is stopped
/// to read them.
pub async fn stored_results(d: &mut Daemon, number: i64) -> Vec<String> {
    d.stop().await;
    let store = d.stopped_store();
    let read = store.read(move |conn| {
        let run = forge_store::runs::by_number(conn, number)?.expect("the run");
        forge_store::run_messages::list(conn, &run.id)
    });
    let stored = read.await.expect("its messages").into_iter();
    stored
        .filter(|m| m.role == forge_core::run::MessageRole::Tool)
        .map(|m| m.content)
        .collect()
}

/// A turn that says `text` and runs `echo`, so the run goes on after it.
pub fn saying(text: &str) -> FakeTurn {
    FakeTurn::call(text, "run_command", &json!({ "command": "echo hi" }))
}

/// The model writes the new file `path`.
pub fn writes(path: &str, content: &str) -> FakeTurn {
    let file = json!({ "path": path, "content": content });
    FakeTurn::call("", "write_file", &file)
}

/// Every tool result any run's model was sent, once each, in order.
pub fn all_results(d: &Daemon) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    for request in d.fake.requests() {
        for result in tool_results(&request.messages) {
            if !all.contains(&result) {
                all.push(result);
            }
        }
    }
    all
}

/// Everything the model was sent in request `request`, as one text.
pub fn asked(d: &Daemon, request: usize) -> String {
    text_of(&d.fake.requests()[request].messages)
}

/// The text of every model request that says `needle`.
pub fn asked_with(d: &Daemon, needle: &str) -> Vec<String> {
    let requests = d.fake.requests();
    let texts = requests.iter().map(|r| text_of(&r.messages));
    texts.filter(|text| text.contains(needle)).collect()
}

fn text_of(messages: &[ChatMessage]) -> String {
    let all: Vec<&str> = messages.iter().map(|m| m.content.as_str()).collect();
    all.join("\n")
}
