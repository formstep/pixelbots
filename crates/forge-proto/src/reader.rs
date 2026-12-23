//! `reader.*` (ADR 37): pages read in a Chrome of yours by Forge's own
//! extension, on the sites you let it.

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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub done: Option<ReaderDone>,
}

/// What became of the page it was given last.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReaderDone {
    pub id: u64,
    pub outcome: ReaderOutcome,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReaderOutcome {
    Page(ReaderPage),
    /// Why Chrome didn't read it.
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

/// The next page to read; none came up for a while when it's `None`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReaderNext {
    pub page: Option<ReaderAsked>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReaderAsked {
    pub id: u64,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReaderReadParams {
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReaderStatus {
    /// Whether the extension is there to read.
    pub connected: bool,
    /// The sites you let it read.
    pub sites: Vec<String>,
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
                done: None,
            },
            &json!({ "profile": "p1", "sites": ["example.com"] }),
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
        on_the_wire(&ReaderNext { page: None }, &json!({ "page": null }));
    }

    #[test]
    fn what_forged_doesnt_know_is_refused() {
        refused::<ReaderNextParams>(json!({ "profile": "p1", "sites": [], "method": "run.list" }));
        refused::<ReaderNextParams>(json!({ "sites": [] }));
        refused::<ReaderDone>(json!({ "id": 1, "outcome": { "run": "it" } }));
        refused::<ReaderReadParams>(json!({ "url": "https://example.com/", "script": "1" }));
    }
}
