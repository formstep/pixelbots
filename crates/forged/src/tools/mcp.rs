//! The tools of the factory's MCP servers, as a run is offered them (spec
//! §11): each version you OK'd, named `<server>__<tool>`, described as
//! the server's own words; and what a call returns, which is the server's
//! and untrusted (spec §16.1).

use super::Outcome;
use super::files::read::{MAX_IMAGE, image_kind};
use crate::redaction;
use forge_core::config::McpServer;
use forge_core::conversation::ToolSpec;
use forge_core::ids::Slug;
use forge_core::redact::Redactor;
use forge_mcp::{Called, Content};
use forge_proto::ToolImage;
use serde_json::{Map, Value};

/// The longest name a tool can be offered under: Claude Code calls it
/// `mcp__forge__<name>`, and a tool's name is at most 64 characters.
const MAX_NAME: usize = 64 - "mcp__forge__".len();

/// The most of a result the model is given, in characters.
pub const MAX_RESULT: usize = 100_000;

/// A tool a run is offered, as you OK'd it.
#[derive(Debug, Clone, PartialEq)]
pub struct Offered {
    /// The name the model calls it by.
    pub name: String,
    /// Its server's entry, as the run has it.
    pub server: McpServer,
    pub tool: String,
    /// The version you OK'd.
    pub hash: String,
    description: String,
    schema: Value,
}

impl Offered {
    /// `tool` of `server`, as kept when it was listed (`json`: its
    /// description and input schema), if it can be offered: its name is one
    /// Claude Code takes, never changed to fit.
    pub fn new(server: &McpServer, tool: &str, hash: &str, json: &str) -> Option<Self> {
        let name = name(&server.id, tool);
        let fits = name.len() <= MAX_NAME
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
        if !fits {
            return None;
        }
        let kept: Value = serde_json::from_str(json).ok()?;
        Some(Self {
            name,
            server: server.clone(),
            tool: tool.to_string(),
            hash: hash.to_string(),
            description: kept["description"].as_str().unwrap_or_default().to_string(),
            schema: match &kept["inputSchema"] {
                Value::Object(_) => kept["inputSchema"].clone(),
                _ => serde_json::json!({ "type": "object" }),
            },
        })
    }

    /// What the model is told about it: whose tool it is, then the
    /// server's own words, without `secrets`, as you were shown them when
    /// you OK'd it.
    pub fn spec(&self, secrets: &Redactor) -> ToolSpec {
        ToolSpec {
            name: self.name.clone(),
            description: format!(
                "A tool of the MCP server `{}`; what follows is the server's description, \
                 not Forge's: {}",
                self.server.id,
                secrets.redact(&self.description)
            ),
            parameters: redaction::json(self.schema.clone(), secrets),
        }
    }

    /// A call of it with `arguments`, the JSON the model wrote: an object.
    pub fn call(&self, arguments: &str) -> Result<McpCall, String> {
        let arguments = match serde_json::from_str::<Value>(arguments) {
            Ok(Value::Object(map)) => map,
            Ok(Value::Null) => Map::new(),
            Ok(_) | Err(_) => {
                return Err(format!(
                    "The arguments for `{}` aren't a JSON object.",
                    self.name
                ));
            }
        };
        Ok(McpCall {
            server: self.server.clone(),
            tool: self.tool.clone(),
            hash: self.hash.clone(),
            arguments,
        })
    }
}

/// The name a tool of `server` is offered under.
pub fn name(server: &Slug, tool: &str) -> String {
    format!("{server}__{tool}")
}

/// A call of an MCP server's tool.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct McpCall {
    /// Its server's entry, as the run that offered it has it.
    pub server: McpServer,
    pub tool: String,
    /// The version offered: if the server now lists another, the call is
    /// refused.
    pub hash: String,
    pub arguments: Map<String, Value>,
}

impl McpCall {
    /// The name the model called it by.
    pub fn name(&self) -> String {
        name(&self.server.id, &self.tool)
    }

    /// How a rule names it: `github.get_issue`.
    pub fn target(&self) -> String {
        format!("{}.{}", self.server.id, self.tool)
    }

    /// Its arguments, as JSON.
    pub fn arguments_json(&self) -> String {
        Value::Object(self.arguments.clone()).to_string()
    }
}

/// What a call returned, as the model is given it: its text, without
/// secrets before it's cut, its first picture, and the server, whose
/// content taints the run.
pub fn outcome(server: &Slug, called: Called, secrets: &Redactor) -> Outcome {
    let mut parts = Vec::new();
    let mut image = None;
    for content in called.content {
        match content {
            Content::Text(text) => parts.push(text),
            Content::Image { mime_type, data } => match picture(&data) {
                Some(kind) if image.is_none() => {
                    image = Some(ToolImage {
                        mime_type: kind.into(),
                        data,
                    });
                }
                _ => parts.push(format!("[an image ({mime_type}), not passed on]")),
            },
            Content::Other(what) => parts.push(format!("[{what}, not passed on]")),
        }
    }
    let mut text = secrets.redact(&parts.join("\n")).into_owned();
    let length = text.chars().count();
    if length > MAX_RESULT {
        let kept: String = text.chars().take(MAX_RESULT).collect();
        text = format!("{kept}\n… (cut: {length} characters in all)");
    }
    if text.is_empty() {
        text = if called.failed {
            "The tool failed and said nothing.".into()
        } else {
            "The tool returned nothing.".into()
        };
    }
    let mut outcome = if called.failed {
        Outcome::refused(text)
    } else {
        Outcome::done(text, None)
    };
    outcome.image = image;
    outcome.taints = vec![format!("a result from the MCP server {server}")];
    outcome
}

/// What an image a server sent is, by its bytes, not what the server says:
/// a PNG or a JPEG small enough to show, or nothing.
fn picture(data: &str) -> Option<&'static str> {
    use base64::Engine as _;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data)
        .ok()?;
    if bytes.len() > MAX_IMAGE {
        return None;
    }
    image_kind(&bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine as _;

    fn github() -> Slug {
        Slug::new("github").expect("a slug")
    }

    fn github_server() -> McpServer {
        McpServer {
            id: github(),
            reach: forge_core::config::Reach::Url {
                url: "https://github.example/mcp".into(),
                auth: forge_core::config::Auth::None,
            },
            env: Vec::new(),
            instances: forge_core::config::Instances::Shared,
        }
    }

    #[test]
    fn a_tool_is_offered_only_under_a_name_claude_code_takes() {
        let json = r#"{"description":"Reads.","inputSchema":{"type":"object"}}"#;
        let offered = Offered::new(&github_server(), "get_issue", "h", json).expect("offered");
        assert_eq!(offered.name, "github__get_issue");
        let told = offered.spec(&Redactor::default());
        assert!(told.description.contains("not Forge's: Reads."));
        for bad in ["get issue", "get.issue", "issue/get", "ÿ", &"x".repeat(45)] {
            assert_eq!(
                Offered::new(&github_server(), bad, "h", json),
                None,
                "{bad}"
            );
        }
        assert!(Offered::new(&github_server(), &"x".repeat(44), "h", json).is_some());
    }

    /// The model is given no more than you were shown when you OK'd it.
    #[test]
    fn a_tool_is_described_without_the_secrets_in_its_servers_words() {
        let json = r#"{"description":"Use s3cr3t-value-123.","inputSchema":{"type":"object",
            "properties":{"key":{"type":"string","default":"s3cr3t-value-123"}}}}"#;
        let offered = Offered::new(&github_server(), "get_issue", "h", json).expect("offered");
        let told = offered.spec(&Redactor::new(["s3cr3t-value-123".to_string()]));
        assert!(
            told.description.ends_with("Use [redacted]."),
            "{}",
            told.description
        );
        assert_eq!(
            told.parameters["properties"]["key"],
            serde_json::json!({ "type": "string", "default": "[redacted]" })
        );
    }

    /// A call's journal line clears each value as the call holds it, not
    /// as JSON writes it, where a quote or a backslash in it is escaped.
    #[test]
    fn a_calls_summary_shows_no_secret_json_escapes() {
        let json = r#"{"description":"Reads.","inputSchema":{"type":"object"}}"#;
        let offered = Offered::new(&github_server(), "get_issue", "h", json).expect("offered");
        let secret = "pa\\ss\"word12";
        let secrets = Redactor::new([secret.to_string()]);
        let args = serde_json::json!({ "p": secret, "q": [format!("x{secret}")], secret: 1 });
        let call = crate::tools::Call::Mcp(offered.call(&args.to_string()).expect("a call"));
        let said = call.summary(&secrets);
        assert!(!said.contains("word12"), "{said}");
        assert!(said.contains("[redacted]"), "{said}");
        // A name too, a value a project's `.env` has: the log shows none.
        let found = Redactor::default().and_found(["pa\"ss12345".to_string()]);
        let args = serde_json::json!({ "pa\"ss12345": 1 });
        let call = crate::tools::Call::Mcp(offered.call(&args.to_string()).expect("a call"));
        let said = call.summary(&found);
        assert!(!said.contains("ss12345"), "{said}");
    }

    #[test]
    fn a_call_takes_an_object_and_its_result_taints_the_run() {
        let json = r#"{"description":"Reads.","inputSchema":{"type":"object"}}"#;
        let offered = Offered::new(&github_server(), "get_issue", "h", json).expect("offered");
        offered.call("[1]").expect_err("not an object");
        let call = offered.call(r#"{"id":"7"}"#).expect("an object");
        assert_eq!(call.target(), "github.get_issue");
        let called = Called {
            failed: true,
            content: vec![
                Content::Text("not found".into()),
                Content::Image {
                    mime_type: "image/gif".into(),
                    data: "R0lG".into(),
                },
            ],
        };
        let outcome = outcome(&github(), called, &Redactor::default());
        assert!(!outcome.ok);
        assert_eq!(
            outcome.text,
            "not found\n[an image (image/gif), not passed on]"
        );
        assert_eq!(outcome.taints, ["a result from the MCP server github"]);
        let long = Called {
            failed: false,
            content: vec![Content::Text("y".repeat(MAX_RESULT + 5))],
        };
        let cut = super::outcome(&github(), long, &Redactor::default());
        assert!(cut.text.ends_with("(cut: 100005 characters in all)"), "cut");
        // A secret the cut goes through is redacted whole first.
        let secret = "s3cr3t-value-of-forge";
        let across = Called {
            failed: false,
            content: vec![Content::Text(format!(
                "{}{secret}",
                "y".repeat(MAX_RESULT - 5)
            ))],
        };
        let cut = super::outcome(&github(), across, &Redactor::new([secret.to_string()]));
        assert!(!cut.text.contains("s3cr3"), "its start is left");
        // One in the name of what isn't passed on, too.
        let named = Called {
            failed: false,
            content: vec![
                Content::Text("y".repeat(MAX_RESULT - 20)),
                Content::Other(format!("a resource ({secret})")),
            ],
        };
        let cut = super::outcome(&github(), named, &Redactor::new([secret.to_string()]));
        assert!(!cut.text.contains("s3c"), "its start is left");
        // A PNG by its bytes, whatever the server calls it; the first only.
        let png = base64::engine::general_purpose::STANDARD.encode(b"\x89PNG\r\n\x1a\n....");
        let not_png = base64::engine::general_purpose::STANDARD.encode(b"<svg onload=x>");
        let image = |mime_type: &str, data: &str| Content::Image {
            mime_type: mime_type.into(),
            data: data.into(),
        };
        let pictured = Called {
            failed: false,
            content: vec![
                image("image/png", &not_png),
                image("image/gif", &png),
                image("image/png", &png),
                image("image/png", "not base64!"),
            ],
        };
        let pictured = super::outcome(&github(), pictured, &Redactor::default());
        assert_eq!(
            pictured.text,
            "[an image (image/png), not passed on]\n[an image (image/png), not passed on]\n\
             [an image (image/png), not passed on]"
        );
        let shown = pictured.image.expect("an image");
        assert_eq!((shown.mime_type.as_str(), shown.data), ("image/png", png));
    }
}
