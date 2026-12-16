//! A bot's memories (spec §5.3): `memory.list`, `memory.search`,
//! `memory.create`, `memory.update` and `memory.delete`.
//!
//! Only you call them: a bot saves memories with its `save_memory` tool,
//! and its session may call no method. Who wrote a memory is never a param.

use serde::{Deserialize, Serialize};

/// A memory, without the secrets known now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MemoryInfo {
    pub id: i64,
    pub bot: String,
    pub text: String,
    pub tags: Vec<String>,
    /// The run that saved it, if a bot did.
    pub run: Option<i64>,
    /// Saved after its run read untrusted content: shown as `!`.
    pub tainted: bool,
    /// Whether you wrote it, or edited it since.
    pub by_you: bool,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
    pub last_used_at_ms: Option<i64>,
    /// How many runs it was given to.
    pub use_count: i64,
}

/// `memory.list`: a bot's memories, the last written first, or the least
/// used first to prune.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MemoryListParams {
    #[serde(default)]
    pub factory: Option<String>,
    pub bot: String,
    #[serde(default)]
    pub least_used: bool,
    #[serde(default)]
    pub limit: Option<u32>,
}

/// `memory.search`: a bot's memories that share words with `query`,
/// written since `since_ms` if given.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MemorySearchParams {
    #[serde(default)]
    pub factory: Option<String>,
    pub bot: String,
    pub query: String,
    #[serde(default)]
    pub since_ms: Option<i64>,
    #[serde(default)]
    pub limit: Option<u32>,
}

/// A list of memories, and how many the bot keeps of the most it may.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MemoryList {
    pub memories: Vec<MemoryInfo>,
    pub count: u32,
    pub max: u32,
}

/// `memory.create`: a memory you write for a bot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MemoryCreateParams {
    #[serde(default)]
    pub factory: Option<String>,
    pub bot: String,
    pub text: String,
    #[serde(default)]
    pub tags: Vec<String>,
}

/// `memory.update`: your text for a memory, and its tags (`None` keeps
/// them).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MemoryUpdateParams {
    #[serde(default)]
    pub factory: Option<String>,
    pub id: i64,
    pub text: String,
    #[serde(default)]
    pub tags: Option<Vec<String>>,
}

/// `memory.delete`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MemoryParams {
    #[serde(default)]
    pub factory: Option<String>,
    pub id: i64,
}
