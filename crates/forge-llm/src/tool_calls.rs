//! Assembling tool calls from a streamed reply.
//!
//! OpenAI-compatible APIs stream a tool call in pieces keyed by its index:
//! the first piece carries the id and the function name, later pieces append
//! to the JSON arguments. This collects the pieces in order.

use crate::ToolCall;
use serde_json::Value;

#[derive(Debug, Default)]
pub struct Assembler {
    calls: Vec<Partial>,
}

#[derive(Debug, Default)]
struct Partial {
    index: u64,
    id: String,
    name: String,
    arguments: String,
}

impl Assembler {
    /// Take one `delta.tool_calls` array from a stream chunk.
    pub fn push(&mut self, pieces: &Value) {
        let Some(pieces) = pieces.as_array() else {
            return;
        };
        for piece in pieces {
            let index = piece["index"].as_u64().unwrap_or(0);
            let pos = if let Some(pos) = self.calls.iter().position(|c| c.index == index) {
                pos
            } else {
                self.calls.push(Partial {
                    index,
                    ..Partial::default()
                });
                self.calls.len() - 1
            };
            let call = &mut self.calls[pos];
            if let Some(id) = piece["id"].as_str().filter(|s| !s.is_empty()) {
                call.id = id.to_string();
            }
            let function = &piece["function"];
            if let Some(name) = function["name"].as_str() {
                call.name.push_str(name);
            }
            if let Some(args) = function["arguments"].as_str() {
                call.arguments.push_str(args);
            }
        }
    }

    /// The finished calls, in index order. A call without an id gets one from
    /// its position, so tool results can always refer to it.
    pub fn finish(mut self) -> Vec<ToolCall> {
        self.calls.sort_by_key(|c| c.index);
        self.calls
            .into_iter()
            .enumerate()
            .map(|(n, c)| ToolCall {
                id: if c.id.is_empty() {
                    format!("call_{n}")
                } else {
                    c.id
                },
                name: c.name,
                arguments: if c.arguments.trim().is_empty() {
                    "{}".into()
                } else {
                    c.arguments
                },
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn joins_pieces_by_index() {
        let mut a = Assembler::default();
        a.push(&json!([{"index": 0, "id": "call_a", "type": "function",
                        "function": {"name": "run_command", "arguments": ""}}]));
        a.push(&json!([{"index": 0, "function": {"arguments": "{\"command\":"}}]));
        a.push(&json!([{"index": 1, "id": "call_b", "function": {"name": "read_file", "arguments": "{}"}}]));
        a.push(&json!([{"index": 0, "function": {"arguments": "\"cargo test\"}"}}]));
        let calls = a.finish();
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[0].id, "call_a");
        assert_eq!(calls[0].name, "run_command");
        assert_eq!(calls[0].arguments, "{\"command\":\"cargo test\"}");
        assert_eq!(calls[1].name, "read_file");
    }

    #[test]
    fn fills_in_missing_ids_and_arguments() {
        let mut a = Assembler::default();
        a.push(&json!([{"index": 0, "function": {"name": "list_files"}}]));
        let calls = a.finish();
        assert_eq!(calls[0].id, "call_0");
        assert_eq!(calls[0].arguments, "{}");
    }
}
