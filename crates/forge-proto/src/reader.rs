//! `reader.*` (ADR 37, ADR 43): pages read in a Chrome of yours by Forge's
//! own extension, on the sites you let it, and what bots do on the ones you
//! switched on for that.

use serde::{Deserialize, Serialize};

/// What the extension says each time it's free: what became of the last
/// page, and that it can read the next.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReaderNextParams {
    /// The Chrome profile it's in, by an id it made there.
    pub profile: String,
    /// The sites you let it read there, like `reddit.com`: each with the
    /// hosts under it.
    pub sites: Vec<String>,
    /// The ones among them where you let bots click and type. An extension
    /// from before it could says nothing here, and is given no step.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acts: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub done: Option<ReaderDone>,
}

/// What became of the page or the step it was given last.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReaderDone {
    pub id: u64,
    pub outcome: ReaderOutcome,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReaderOutcome {
    /// The page it read, or the one its step left the tab on; the text is
    /// then what the step has to say.
    Page(ReaderPage),
    /// Why Chrome didn't do it.
    Failed(String),
}

/// A page as Chrome showed it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReaderPage {
    /// Where it was in the end: a site may send its visitor on.
    pub url: String,
    pub title: String,
    /// The site's HTTP status, when Chrome says it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<u16>,
    /// Its words, each link as `[words](address)`.
    pub text: String,
}

/// What the extension does next: read a page, take a step or close tabs.
/// Nothing came up for a while when it's none of them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReaderNext {
    pub page: Option<ReaderAsked>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<ReaderStep>,
    /// Tabs to close, by the names steps gave them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub close: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReaderAsked {
    pub id: u64,
    pub url: String,
    /// How many seconds its words must stay the same before it's read; the
    /// extension knows when it isn't said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settle: Option<u8>,
}

/// One step in a tab that stays open.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReaderStep {
    pub id: u64,
    /// The tab's name: the first `goto` that names it opens it.
    pub tab: String,
    pub reach: ReaderReach,
    pub what: ReaderWhat,
}

/// Which of your sites a step may lead its tab to: Chrome keeps it from the
/// others, wherever a page sends it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReaderReach {
    #[default]
    Listed,
    /// The ones where you let bots click and type.
    SwitchedOn,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReaderWhat {
    Goto {
        url: String,
    },
    Snapshot,
    /// An element by its number in the last snapshot: `3` for `@e3`.
    Click {
        element: u32,
    },
    Fill {
        element: u32,
        text: String,
    },
    Press {
        key: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReaderReadParams {
    pub url: String,
    /// See [`ReaderAsked::settle`]: 1 to 20.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settle: Option<u8>,
}

/// A step of yours, or of a factory's own server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReaderStepParams {
    /// The tab's name, made up by whoever takes the steps.
    pub tab: String,
    /// The words after `forge browser chrome`.
    pub words: Vec<String>,
    #[serde(default)]
    pub reach: ReaderReach,
}

/// The tab after a step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReaderStepped {
    /// The page it's on; none once it's closed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// What a bot is told.
    pub text: String,
}

/// What a page that wasn't read says beside why (an RPC error's `data`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReaderSentOn {
    /// Where it sent Chrome on to, which wasn't opened.
    pub sent_on: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReaderStatus {
    /// Whether the extension is there to read.
    pub connected: bool,
    /// The sites you let it read.
    pub sites: Vec<String>,
    /// The ones among them where bots may click and type.
    #[serde(default)]
    pub acts: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{on_the_wire, refused};
    use serde_json::json;

    /// The extension is written in JavaScript: these are the shapes it
    /// sends and reads.
    #[test]
    fn the_extension_and_forged_say_the_same() {
        on_the_wire(
            &ReaderNextParams {
                profile: "p1".into(),
                sites: vec!["example.com".into()],
                acts: None,
                done: None,
            },
            &json!({ "profile": "p1", "sites": ["example.com"] }),
        );
        on_the_wire(
            &ReaderNextParams {
                profile: "p1".into(),
                sites: vec!["example.com".into()],
                acts: Some(vec!["example.com".into()]),
                done: None,
            },
            &json!({ "profile": "p1", "sites": ["example.com"], "acts": ["example.com"] }),
        );
        on_the_wire(
            &ReaderDone {
                id: 3,
                outcome: ReaderOutcome::Page(ReaderPage {
                    url: "https://example.com/".into(),
                    title: "Example".into(),
                    status: Some(200),
                    text: "words".into(),
                }),
            },
            &json!({ "id": 3, "outcome": { "page": {
                "url": "https://example.com/", "title": "Example", "status": 200, "text": "words"
            } } }),
        );
        on_the_wire(
            &ReaderDone {
                id: 4,
                outcome: ReaderOutcome::Failed("no".into()),
            },
            &json!({ "id": 4, "outcome": { "failed": "no" } }),
        );
        on_the_wire(&ReaderNext::default(), &json!({ "page": null }));
        on_the_wire(
            &ReaderNext {
                page: Some(ReaderAsked {
                    id: 5,
                    url: "https://example.com/".into(),
                    settle: Some(8),
                }),
                ..ReaderNext::default()
            },
            &json!({ "page": { "id": 5, "url": "https://example.com/", "settle": 8 } }),
        );
        on_the_wire(
            &ReaderNext {
                close: vec!["r1".into()],
                ..ReaderNext::default()
            },
            &json!({ "page": null, "close": ["r1"] }),
        );
        for (what, said) in [
            (
                ReaderWhat::Goto {
                    url: "https://example.com/".into(),
                },
                json!({ "goto": { "url": "https://example.com/" } }),
            ),
            (ReaderWhat::Snapshot, json!("snapshot")),
            (
                ReaderWhat::Click { element: 3 },
                json!({ "click": { "element": 3 } }),
            ),
            (
                ReaderWhat::Fill {
                    element: 1,
                    text: "hi".into(),
                },
                json!({ "fill": { "element": 1, "text": "hi" } }),
            ),
            (
                ReaderWhat::Press {
                    key: "Enter".into(),
                },
                json!({ "press": { "key": "Enter" } }),
            ),
        ] {
            on_the_wire(
                &ReaderStep {
                    id: 6,
                    tab: "r1".into(),
                    reach: ReaderReach::SwitchedOn,
                    what,
                },
                &json!({ "id": 6, "tab": "r1", "reach": "switched_on", "what": said }),
            );
        }
    }

    #[test]
    fn what_forged_doesnt_know_is_refused() {
        refused::<ReaderNextParams>(json!({ "profile": "p1", "sites": [], "method": "run.list" }));
        refused::<ReaderNextParams>(json!({ "sites": [] }));
        refused::<ReaderDone>(json!({ "id": 1, "outcome": { "run": "it" } }));
        refused::<ReaderReadParams>(json!({ "url": "https://example.com/", "script": "1" }));
        let step =
            |reach: &str, what| json!({ "id": 1, "tab": "r1", "reach": reach, "what": what });
        on_the_wire(
            &ReaderStep {
                id: 1,
                tab: "r1".into(),
                reach: ReaderReach::Listed,
                what: ReaderWhat::Snapshot,
            },
            &step("listed", json!("snapshot")),
        );
        refused::<ReaderStep>(step("listed", json!({ "eval": { "js": "1" } })));
        refused::<ReaderStep>(step("all", json!("snapshot")));
        refused::<ReaderStep>(json!({ "id": 1, "tab": "r1", "what": "snapshot" }));
        refused::<ReaderStepParams>(json!({ "tab": "r1", "words": ["snapshot"], "acts": ["*"] }));
        refused::<ReaderStepParams>(json!({ "tab": "r1", "words": ["snapshot"], "reach": "all" }));
    }
}
