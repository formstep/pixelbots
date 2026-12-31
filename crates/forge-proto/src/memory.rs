//! A bot's memories (spec §5.3): `memory.list` and `memory.search`.
//!
//! Only you call them, and they change nothing: a bot keeps its memories up
//! with its tools, and its session may call no method.

use serde::{Deserialize, Serialize};

/// A memory, without the secrets known now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MemoryInfo {
    pub id: i64,
    pub bot: String,
    pub text: String,
    pub tags: Vec<String>,
    pub whose: MemoryWhose,
    /// What it was learned from, in its bot's words, if that was kept.
    pub why: Option<String>,
    /// Where it was learned: a card (`#84`), or else the chat its run was in,
    /// as `channel.history` names it. `None` if you wrote it.
    pub place: Option<String>,
    /// Saved after its run read untrusted content: shown as `!`.
    pub tainted: bool,
    /// Whether you once wrote it, or edited it.
    pub by_you: bool,
    pub updated_at_ms: i64,
    pub last_used_at_ms: Option<i64>,
    /// How much it's worth, in hundredths (ADR 67); an older forged doesn't
    /// say.
    #[serde(default)]
    pub score: Option<i64>,
}

/// Which projects a memory is for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoryWhose {
    Project(String),
    EveryProject,
    /// Its bot saved it before its project was kept.
    NotKnown,
}

/// A memory that went, as it was, and how it did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GoneMemory {
    pub memory: MemoryInfo,
    pub gone: MemoryGone,
}

/// When, how and why a memory went.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MemoryGone {
    pub at_ms: i64,
    pub how: MemoryWent,
    /// In its bot's words, if it gave any; in Forge's for one that said the
    /// same as another, was wrong too often or wasn't needed for a while.
    pub why: Option<String>,
    /// Where it went, as [`MemoryInfo::place`] says it.
    pub place: Option<String>,
    /// The text that stands in its place now, if one does.
    pub now: Option<String>,
}

/// How a memory went.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoryWent {
    /// Another took its place.
    Replaced,
    /// Its bot dropped it, or its score ran out.
    Dropped,
    /// It had the lowest score when its bot saved one too many.
    MadeRoom,
    /// You deleted it, when you still could.
    Deleted,
    /// Forge made a new bot with the id of the one that kept it.
    EarlierBot,
}

/// `memory.list`: a bot's memories, the last written first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MemoryListParams {
    #[serde(default)]
    pub factory: Option<String>,
    pub bot: String,
    /// The most of those it keeps.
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
    /// Those that went in the last 30 days, the last gone first. A search
    /// has none.
    pub gone: Vec<GoneMemory>,
    pub count: u32,
    pub max: u32,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{on_the_wire, read, refused};
    use serde_json::json;

    #[test]
    fn a_memory_says_whose_it_is_what_it_was_learned_from_and_how_it_went() {
        let memory = MemoryInfo {
            id: 4,
            bot: "developer".into(),
            text: "Use npm for the scripts.".into(),
            tags: vec!["npm".into()],
            whose: MemoryWhose::Project("shop".into()),
            why: Some("the lockfile was npm's".into()),
            place: Some("#72".into()),
            tainted: true,
            by_you: false,
            updated_at_ms: 20,
            last_used_at_ms: None,
            score: Some(60),
        };
        let wire = json!({
            "id": 4, "bot": "developer", "text": "Use npm for the scripts.", "tags": ["npm"],
            "whose": { "project": "shop" }, "why": "the lockfile was npm's", "place": "#72",
            "tainted": true, "by_you": false, "updated_at_ms": 20, "last_used_at_ms": null,
            "score": 60,
        });
        let mut older = wire.clone();
        older.as_object_mut().expect("a memory").remove("score");
        assert_eq!(
            read::<MemoryInfo>(older).score,
            None,
            "from an older forged"
        );
        let gone = GoneMemory {
            memory: memory.clone(),
            gone: MemoryGone {
                at_ms: 30,
                how: MemoryWent::MadeRoom,
                why: None,
                place: Some("shop".into()),
                now: None,
            },
        };
        let gone_wire = json!({
            "memory": wire,
            "gone": {
                "at_ms": 30, "how": "made_room", "why": null, "place": "shop", "now": null,
            },
        });
        refused::<GoneMemory>(json!({ "memory": wire }));
        on_the_wire(
            &MemoryList {
                memories: vec![memory],
                gone: vec![gone],
                count: 1,
                max: 500,
            },
            &json!({ "memories": [wire], "gone": [gone_wire], "count": 1, "max": 500 }),
        );
        on_the_wire(&MemoryWhose::EveryProject, &json!("every_project"));
        on_the_wire(&MemoryWhose::NotKnown, &json!("not_known"));
        on_the_wire(&MemoryWent::EarlierBot, &json!("earlier_bot"));
    }

    #[test]
    fn listing_and_searching_name_a_bot_and_default_the_rest() {
        let listed: MemoryListParams = read(json!({ "bot": "qa" }));
        assert_eq!((listed.factory, listed.limit), (None, None));
        on_the_wire(
            &MemoryListParams {
                factory: Some("acme".into()),
                bot: "qa".into(),
                limit: Some(5),
            },
            &json!({ "factory": "acme", "bot": "qa", "limit": 5 }),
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
}
