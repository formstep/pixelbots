//! A server's tools as Forge keeps them, each with a hash of everything the
//! model is shown of it, and what a call returns.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::fmt::Write as _;

/// One of a server's tools: what the model reads about it, and the hash of
/// that, so a change to it is noticed (spec §11).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tool {
    pub name: String,
    pub description: String,
    /// The JSON Schema of its arguments.
    pub input_schema: Value,
    /// Its `annotations` (hints such as `readOnlyHint`), as the server sent
    /// them; `null` when it sent none.
    pub annotations: Value,
    /// The hash of the above, and of its title and output schema.
    pub hash: String,
}

impl Tool {
    /// A tool from what `tools/list` gave for it. The hash covers every
    /// field the model may be shown, so a server can't change what a tool
    /// says it does without its hash changing.
    pub fn from_listed(listed: &Value) -> Option<Self> {
        let name = listed.get("name")?.as_str()?.to_string();
        let mut hashed = Map::new();
        for key in [
            "name",
            "title",
            "description",
            "inputSchema",
            "outputSchema",
            "annotations",
        ] {
            if let Some(value) = listed.get(key) {
                hashed.insert(key.to_string(), value.clone());
            }
        }
        Some(Self {
            name,
            description: listed
                .get("description")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            input_schema: listed
                .get("inputSchema")
                .cloned()
                .unwrap_or_else(|| serde_json::json!({ "type": "object" })),
            annotations: listed.get("annotations").cloned().unwrap_or(Value::Null),
            hash: hash(&Value::Object(hashed)),
        })
    }
}

/// The SHA-256 of `value` written with its object keys sorted, so the same
/// tool hashes the same whatever order a server lists its fields in.
pub fn hash(value: &Value) -> String {
    let mut text = String::new();
    canonical(value, &mut text);
    let digest = Sha256::digest(text.as_bytes());
    digest.iter().fold(String::with_capacity(64), |mut hex, b| {
        let _ = write!(hex, "{b:02x}");
        hex
    })
}

fn canonical(value: &Value, out: &mut String) {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            out.push('{');
            for (i, key) in keys.into_iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&Value::String(key.clone()).to_string());
                out.push(':');
                canonical(&map[key], out);
            }
            out.push('}');
        }
        Value::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                canonical(item, out);
            }
            out.push(']');
        }
        other => out.push_str(&other.to_string()),
    }
}

/// What a call returned: its content in order, and whether the server said
/// the call failed.
#[derive(Debug, Clone, PartialEq)]
pub struct Called {
    pub failed: bool,
    pub content: Vec<Content>,
}

/// One piece of a call's result.
#[derive(Clone, PartialEq)]
pub enum Content {
    Text(String),
    /// An image, base64 as the server sent it.
    Image {
        mime_type: String,
        data: String,
    },
    /// Anything else (audio, a resource), described, not passed on.
    Other(String),
}

impl std::fmt::Debug for Content {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Text(text) => f.debug_tuple("Text").field(text).finish(),
            Self::Image { mime_type, data } => f
                .debug_struct("Image")
                .field("mime_type", mime_type)
                .field("bytes", &data.len())
                .finish(),
            Self::Other(what) => f.debug_tuple("Other").field(what).finish(),
        }
    }
}

impl Called {
    /// A result from what `tools/call` gave. Structured content a server
    /// sent without text is shown as its JSON.
    pub fn from_result(result: &Value) -> Self {
        let mut content: Vec<Content> = result
            .get("content")
            .and_then(Value::as_array)
            .map(|blocks| blocks.iter().map(block).collect())
            .unwrap_or_default();
        if content.is_empty()
            && let Some(structured) = result.get("structuredContent")
        {
            content.push(Content::Text(structured.to_string()));
        }
        Self {
            failed: result.get("isError").and_then(Value::as_bool) == Some(true),
            content,
        }
    }
}

fn block(block: &Value) -> Content {
    let text = |key: &str| block.get(key).and_then(Value::as_str).map(str::to_string);
    match block.get("type").and_then(Value::as_str) {
        Some("text") => Content::Text(text("text").unwrap_or_default()),
        Some("image") => match (text("mimeType"), text("data")) {
            (Some(mime_type), Some(data)) => Content::Image { mime_type, data },
            _ => Content::Other("an image without its data".into()),
        },
        Some("resource") => match block["resource"].get("text").and_then(Value::as_str) {
            Some(text) => Content::Text(text.to_string()),
            None => Content::Other(format!(
                "a resource ({})",
                block["resource"]["uri"].as_str().unwrap_or("no address")
            )),
        },
        Some("resource_link") => Content::Other(format!(
            "a link to {}",
            block["uri"].as_str().unwrap_or("a resource")
        )),
        Some(other) => Content::Other(format!("{other} content")),
        None => Content::Other("content of no type".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_tools_hash_is_the_same_in_any_key_order_and_changes_with_what_it_says() {
        let listed = json!({
            "name": "get_issue",
            "description": "Get an issue.",
            "inputSchema": { "type": "object", "properties": { "id": { "type": "string" } } },
        });
        let reordered = json!({
            "inputSchema": { "properties": { "id": { "type": "string" } }, "type": "object" },
            "description": "Get an issue.",
            "name": "get_issue",
            "_meta": { "ignored": true },
            "icons": [],
        });
        let tool = Tool::from_listed(&listed).expect("a tool");
        assert_eq!(
            tool.hash,
            Tool::from_listed(&reordered).expect("a tool").hash
        );
        assert_eq!(tool.hash.len(), 64);
        for changed in [
            json!({ "description": "Get an issue, and email it." }),
            json!({ "title": "Issue" }),
            json!({ "annotations": { "readOnlyHint": false } }),
            json!({ "inputSchema": { "type": "object" } }),
            json!({ "outputSchema": { "type": "object" } }),
        ] {
            let mut other = listed.clone();
            for (k, v) in changed.as_object().expect("an object") {
                other[k] = v.clone();
            }
            let other = Tool::from_listed(&other).expect("a tool");
            assert_ne!(tool.hash, other.hash, "{changed}");
        }
        assert_eq!(
            Tool::from_listed(&json!({ "description": "no name" })),
            None
        );
    }

    #[test]
    fn a_result_keeps_its_text_and_images_and_describes_the_rest() {
        let called = Called::from_result(&json!({
            "isError": true,
            "content": [
                { "type": "text", "text": "one" },
                { "type": "image", "mimeType": "image/png", "data": "iVBO" },
                { "type": "audio", "mimeType": "audio/wav", "data": "UklG" },
                { "type": "resource", "resource": { "uri": "file:///a", "text": "two" } },
                { "type": "resource", "resource": { "uri": "file:///b", "blob": "AA==" } },
                { "type": "resource_link", "uri": "file:///c", "name": "c" },
            ],
        }));
        assert!(called.failed);
        assert_eq!(
            called.content,
            [
                Content::Text("one".into()),
                Content::Image {
                    mime_type: "image/png".into(),
                    data: "iVBO".into()
                },
                Content::Other("audio content".into()),
                Content::Text("two".into()),
                Content::Other("a resource (file:///b)".into()),
                Content::Other("a link to file:///c".into()),
            ]
        );
        let structured = Called::from_result(&json!({ "structuredContent": { "n": 1 } }));
        assert!(!structured.failed);
        assert_eq!(structured.content, [Content::Text(r#"{"n":1}"#.into())]);
    }
}
