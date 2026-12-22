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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{on_the_wire, read, refused};
    use serde_json::json;

    #[test]
    fn a_memory_says_where_it_came_from_and_how_often_it_was_used() {
        let memory = MemoryInfo {
            id: 4,
            bot: "developer".into(),
            text: "The shop's tests need Postgres up.".into(),
            tags: vec!["shop".into(), "tests".into()],
            run: Some(152),
            tainted: true,
            by_you: false,
            created_at_ms: 10,
            updated_at_ms: 20,
            last_used_at_ms: None,
            use_count: 3,
        };
        let wire = json!({
            "id": 4, "bot": "developer", "text": "The shop's tests need Postgres up.",
            "tags": ["shop", "tests"], "run": 152, "tainted": true, "by_you": false,
            "created_at_ms": 10, "updated_at_ms": 20, "last_used_at_ms": null, "use_count": 3,
        });
        on_the_wire(&memory, &wire);
        let list = MemoryList {
            memories: vec![memory],
            count: 1,
            max: 200,
        };
        on_the_wire(
            &list,
            &json!({ "memories": [wire], "count": 1, "max": 200 }),
        );
    }

    #[test]
    fn listing_and_searching_name_a_bot_and_default_the_rest() {
        let listed: MemoryListParams = read(json!({ "bot": "qa" }));
        assert_eq!(
            listed,
            MemoryListParams {
                factory: None,
                bot: "qa".into(),
                least_used: false,
                limit: None,
            }
        );
        on_the_wire(
            &MemoryListParams {
                factory: Some("acme".into()),
                bot: "qa".into(),
                least_used: true,
                limit: Some(5),
            },
            &json!({ "factory": "acme", "bot": "qa", "least_used": true, "limit": 5 }),
        );
        let searched: MemorySearchParams = read(json!({ "bot": "qa", "query": "postgres" }));
        assert_eq!((searched.since_ms, searched.limit), (None, None));
        on_the_wire(
            &MemorySearchParams {
                factory: None,
                bot: "qa".into(),
                query: "postgres".into(),
                since_ms: Some(7),
                limit: Some(3),
            },
            &json!({ "factory": null, "bot": "qa", "query": "postgres", "since_ms": 7, "limit": 3 }),
        );
        refused::<MemoryListParams>(json!({}));
        refused::<MemorySearchParams>(json!({ "bot": "qa" }));
    }

    /// Who wrote a memory, and which run, are forged's to say: no param
    /// names them.
    #[test]
    fn nobody_writes_a_memory_as_a_bot_or_a_run() {
        let made: MemoryCreateParams = read(json!({ "bot": "qa", "text": "x" }));
        assert_eq!(made.tags, Vec::<String>::new());
        on_the_wire(
            &MemoryCreateParams {
                factory: None,
                bot: "qa".into(),
                text: "x".into(),
                tags: vec!["a".into()],
            },
            &json!({ "factory": null, "bot": "qa", "text": "x", "tags": ["a"] }),
        );
        for extra in ["run", "by", "by_you", "tainted", "created_by"] {
            let mut create = json!({ "bot": "qa", "text": "x" });
            create[extra] = json!(1);
            refused::<MemoryCreateParams>(create);
            let mut update = json!({ "id": 1, "text": "x" });
            update[extra] = json!(1);
            refused::<MemoryUpdateParams>(update);
        }
        // Tags left out keep the memory's own; an empty list clears them.
        let kept: MemoryUpdateParams = read(json!({ "id": 1, "text": "x" }));
        assert_eq!(kept.tags, None);
        let cleared: MemoryUpdateParams = read(json!({ "id": 1, "text": "x", "tags": [] }));
        assert_eq!(cleared.tags, Some(Vec::new()));
        on_the_wire(
            &MemoryParams {
                factory: None,
                id: 9,
            },
            &json!({ "factory": null, "id": 9 }),
        );
        refused::<MemoryParams>(json!({ "id": 9, "bot": "qa" }));
    }
}
