//! What a card's work came to, as its bot shows it to you (spec §10.5, ADR
//! 70): `result.list`, `result.picture` and the event `result.shown`.
//!
//! These are the Mac socket's params; a paired phone uses `phone`'s
//! explicit-factory params and bounded picture reply. A bot has only its
//! tool `show_result`.

use serde::{Deserialize, Serialize};

/// `result.list`: the factory's results, the last shown first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResultListParams {
    #[serde(default)]
    pub factory: Option<String>,
    #[serde(default = "crate::methods::default_limit")]
    pub limit: u32,
    /// A project requests a page reply; absent keeps the legacy array reply.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<ResultCursor>,
}

/// Exclusive place in newest-first result order, including timestamp ties.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResultCursor {
    pub at_ms: i64,
    pub card: u64,
}

/// A project's visible results. Total counts the whole project, not just
/// what remains before the cursor. No pictures are included.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResultPage {
    pub results: Vec<ResultInfo>,
    pub total: u64,
    pub next: Option<ResultCursor>,
}

/// `result.picture`: one of the pictures of a card's result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResultPictureParams {
    #[serde(default)]
    pub factory: Option<String>,
    pub card: u64,
    pub side: PictureSide,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PictureSide {
    Before,
    After,
}

/// What a card's work came to, without its pictures.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResultInfo {
    pub card: u64,
    pub title: String,
    pub project: String,
    pub bot: String,
    pub run: u64,
    /// What's different now, in the bot's words. Without the secrets known
    /// now, as all the bot wrote here is.
    pub words: String,
    pub tried: Vec<TriedInfo>,
    /// Shown by a run that had read untrusted content: shown as `!`.
    pub tainted: bool,
    pub at_ms: i64,
    /// The last move into Done after this result was shown; absent until
    /// accepted, or while the card is no longer in Done.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub done_at_ms: Option<i64>,
    /// Which pictures there are to ask for.
    pub pictures: Vec<PictureSide>,
}

/// Something the bot tried, and whether it worked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TriedInfo {
    pub words: String,
    pub worked: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{on_the_wire, read, refused};
    use serde_json::json;

    #[test]
    fn project_pages_accept_a_tied_timestamp_cursor_but_no_other_fields() {
        let legacy: ResultListParams = read(json!({}));
        assert_eq!((legacy.project, legacy.before), (None, None));
        let page: ResultListParams = read(json!({
            "project":"shop", "before":{"at_ms":7,"card":83}
        }));
        assert_eq!(page.before, Some(ResultCursor { at_ms: 7, card: 83 }));
        for bad in [
            json!({"project":"shop","before":{"at_ms":7}}),
            json!({"project":"shop","before":{"at_ms":7,"card":-1}}),
            json!({"project":"shop","before":{"at_ms":7,"card":83,"path":".env"}}),
            json!({"project":"shop","offset":200}),
            json!({"project":"shop","done_at_ms":11}),
            json!({"project":"shop","limit":-1}),
        ] {
            refused::<ResultListParams>(bad);
        }
        on_the_wire(
            &ResultPage {
                results: vec![],
                total: 0,
                next: None,
            },
            &json!({"results":[],"total":0,"next":null}),
        );
    }

    #[test]
    fn a_result_says_which_pictures_it_has_and_holds_none() {
        on_the_wire(
            &ResultInfo {
                card: 83,
                title: "Semicolons".into(),
                project: "shop".into(),
                bot: "developer".into(),
                run: 151,
                words: "The export opens in Excel".into(),
                tried: vec![TriedInfo {
                    words: "Opens in Excel".into(),
                    worked: true,
                }],
                tainted: false,
                at_ms: 7,
                done_at_ms: None,
                pictures: vec![PictureSide::Before, PictureSide::After],
            },
            &json!({
                "card": 83, "title": "Semicolons", "project": "shop", "bot": "developer",
                "run": 151, "words": "The export opens in Excel",
                "tried": [{ "words": "Opens in Excel", "worked": true }],
                "tainted": false, "at_ms": 7, "pictures": ["before", "after"],
            }),
        );
    }

    #[test]
    fn acceptance_is_optional_and_only_a_timestamp_is_added() {
        let legacy = json!({
            "card":83,"title":"Export","project":"shop","bot":"developer","run":151,
            "words":"It opens","tried":[],"tainted":false,"at_ms":7,"pictures":[]
        });
        let preview: ResultInfo = read(legacy.clone());
        assert_eq!(preview.done_at_ms, None);
        on_the_wire(&preview, &legacy);
        let mut finished = legacy.clone();
        finished["done_at_ms"] = json!(11);
        let accepted: ResultInfo = read(finished.clone());
        assert_eq!(accepted.done_at_ms, Some(11));
        on_the_wire(&accepted, &finished);
        for bad in [json!("11"), json!({"approval":8}), json!([])] {
            let mut wrong = legacy.clone();
            wrong["done_at_ms"] = bad;
            refused::<ResultInfo>(wrong);
        }
        let mut wrong = legacy;
        wrong["approval_id"] = json!(8);
        refused::<ResultInfo>(wrong);
    }

    #[test]
    fn a_picture_is_asked_for_by_its_card_never_by_a_path() {
        let asked: ResultPictureParams = read(json!({ "card": 83, "side": "after" }));
        assert_eq!((asked.card, asked.side), (83, PictureSide::After));
        refused::<ResultPictureParams>(json!({ "path": "/etc/passwd", "side": "after" }));
        refused::<ResultPictureParams>(json!({ "card": 83, "side": "both" }));
        refused::<ResultPictureParams>(json!({ "card": 83 }));
    }
}
