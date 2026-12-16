//! The tools a bot's session calls (spec §12): `tool.list` and `tool.call`.
//!
//! Only a connection that said hello with its session's token may call
//! them, and it may call nothing else: what it does is the bot's, never
//! yours. Which run and bot that is comes from the token, never a param.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A tool the session may call: Forge's name for it, what it does, and a
/// JSON Schema for its arguments.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToolInfo {
    pub name: String,
    pub description: String,
    pub input_schema: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToolList {
    pub tools: Vec<ToolInfo>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToolCallParams {
    pub name: String,
    /// As the model wrote them; the tool checks them.
    #[serde(default)]
    pub arguments: Value,
}

/// What the model is told. `is_error` marks a call that was refused or
/// failed; the text says why.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToolCallResult {
    pub text: String,
    pub is_error: bool,
    /// A picture the model sees beside the text: an image file it read.
    /// Never kept: the run's journal has only the text, which describes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<ToolImage>,
}

/// An image a tool gives the model, as MCP carries one.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToolImage {
    /// `image/png` or `image/jpeg`.
    pub mime_type: String,
    /// The image, base64.
    pub data: String,
}

impl std::fmt::Debug for ToolImage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "ToolImage({}, {} base64 bytes)",
            self.mime_type,
            self.data.len()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_call_names_no_run_bot_or_caller() {
        let ok = json!({ "name": "read_file", "arguments": { "path": "a" } });
        serde_json::from_value::<ToolCallParams>(ok.clone()).expect("a call");
        for field in ["run", "bot", "token", "by"] {
            let mut extra = ok.clone();
            extra[field] = json!("x");
            serde_json::from_value::<ToolCallParams>(extra).expect_err(field);
        }
    }
}
