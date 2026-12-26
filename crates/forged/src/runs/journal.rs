//! A run's conversation as it is stored (`run_messages`) and as the model
//! sees it.

use forge_core::conversation::{ChatMessage, Role, ToolCall};
use forge_core::run::MessageRole;
use forge_store::run_messages::{self, NewRunMessage, RunMessage};
use forge_store::{StoreError, Tx};

/// Append a message to the run's stored conversation.
pub fn append(tx: &mut Tx<'_>, run_id: &str, m: &ChatMessage) -> Result<i64, StoreError> {
    let calls = if m.tool_calls.is_empty() {
        None
    } else {
        Some(
            serde_json::to_string(&m.tool_calls)
                .map_err(|e| StoreError::Corrupt(format!("tool calls can't be saved: {e}")))?,
        )
    };
    run_messages::append(
        tx,
        run_id,
        NewRunMessage {
            role: stored_role(m.role),
            content: &m.content,
            tool_calls: calls.as_deref(),
            tool_call_id: m.tool_call_id.as_deref(),
        },
    )
}

/// A stored message as the model sees it.
pub fn to_chat(m: &RunMessage) -> Result<ChatMessage, StoreError> {
    let tool_calls: Vec<ToolCall> = match &m.tool_calls {
        Some(json) => serde_json::from_str(json).map_err(|e| {
            StoreError::Corrupt(format!("message {} has unreadable tool calls: {e}", m.seq))
        })?,
        None => Vec::new(),
    };
    Ok(ChatMessage {
        role: role(m.role),
        content: m.content.clone(),
        tool_calls,
        tool_call_id: m.tool_call_id.clone(),
    })
}

fn stored_role(role: Role) -> MessageRole {
    match role {
        Role::System => MessageRole::System,
        Role::User => MessageRole::User,
        Role::Assistant => MessageRole::Assistant,
        Role::Tool => MessageRole::Tool,
    }
}

fn role(role: MessageRole) -> Role {
    match role {
        MessageRole::System => Role::System,
        MessageRole::User => Role::User,
        MessageRole::Assistant => Role::Assistant,
        MessageRole::Tool => Role::Tool,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roles_and_calls_survive_the_round_trip() {
        let calls = vec![ToolCall {
            id: "c1".into(),
            name: "read_file".into(),
            arguments: r#"{"path":"a"}"#.into(),
            message: Some("msg_1".into()),
        }];
        for m in [
            ChatMessage::system("s"),
            ChatMessage::user("u"),
            ChatMessage::assistant_calling("reading", calls.clone()),
            ChatMessage::tool_result("c1", "text"),
        ] {
            let stored = RunMessage {
                seq: 1,
                role: stored_role(m.role),
                content: m.content.clone(),
                tool_calls: (!m.tool_calls.is_empty())
                    .then(|| serde_json::to_string(&m.tool_calls).unwrap()),
                tool_call_id: m.tool_call_id.clone(),
            };
            assert_eq!(to_chat(&stored).unwrap(), m);
        }
    }
}
