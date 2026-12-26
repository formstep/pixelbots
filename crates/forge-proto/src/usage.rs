//! `usage.summary`: what the factory's runs used (spec §14.2), for the
//! factory page. A run counts on the day it was made, with all it used,
//! as the budgets that stop routines count it.

use serde::{Deserialize, Serialize};

/// `usage.summary`: what the runs of `project` used, or of every project.
/// A field it doesn't know is refused: a misspelled `project` would be
/// answered with every project's use.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UsageSummaryParams {
    #[serde(default)]
    pub factory: Option<String>,
    #[serde(default)]
    pub project: Option<String>,
}

/// `usage.summary`'s reply.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UsageSummary {
    /// The tokens a day that routines start nothing over
    /// (`daily_tokens` in `forge.toml`).
    pub daily_tokens: u64,
    pub today: Used,
    /// Today's by bot, the most first, as the lists below.
    pub by_bot: Vec<UsedBy>,
    /// Today's by the routine that started the work; none for yours.
    pub by_start: Vec<UsedBy>,
    /// Today's by the card worked on.
    pub by_card: Vec<UsedOnCard>,
    /// This week by day, from Monday to today.
    pub week: Vec<UsedInDay>,
    /// How many of today's runs failed.
    pub failed: u32,
    /// How many times bots asked for you today.
    pub asks: u32,
    /// How long you took to answer those you did, on average.
    pub answered_in_ms: Option<i64>,
}

/// Tokens, and the runs that used them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Used {
    pub tokens: u64,
    pub runs: u32,
}

/// What one bot's runs used, or those one routine started.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsedBy {
    /// Its id; none for what no routine started.
    pub name: Option<String>,
    #[serde(flatten)]
    pub used: Used,
}

/// What the runs for one card used.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsedOnCard {
    /// None for the runs that worked on no card.
    pub card: Option<u64>,
    /// The card's title now, while there's such a card.
    pub title: Option<String>,
    #[serde(flatten)]
    pub used: Used,
}

/// What a day's runs used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsedInDay {
    /// When the day began on this Mac.
    pub from_ms: i64,
    #[serde(flatten)]
    pub used: Used,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::on_the_wire;
    use serde_json::json;

    #[test]
    fn use_is_asked_for_of_one_project_or_of_all() {
        let all: UsageSummaryParams = crate::testing::read(json!({ "factory": "acme" }));
        assert_eq!(all.project, None);
        let one = UsageSummaryParams {
            factory: None,
            project: Some("shop".into()),
        };
        on_the_wire(&one, &json!({ "factory": null, "project": "shop" }));
        let misspelled = json!({ "projct": "shop" });
        serde_json::from_value::<UsageSummaryParams>(misspelled).expect_err("no such field");
    }

    #[test]
    fn what_was_used_goes_flat_beside_who_used_it() {
        let used = Used {
            tokens: 41_000,
            runs: 2,
        };
        let summary = UsageSummary {
            daily_tokens: 2_000_000,
            today: used,
            by_bot: vec![UsedBy {
                name: Some("reviewer".into()),
                used,
            }],
            by_start: vec![UsedBy { name: None, used }],
            by_card: vec![UsedOnCard {
                card: Some(61),
                title: Some("Export".into()),
                used,
            }],
            week: vec![UsedInDay { from_ms: 5, used }],
            failed: 1,
            asks: 3,
            answered_in_ms: Some(240_000),
        };
        let wire = json!({
            "daily_tokens": 2_000_000,
            "today": { "tokens": 41_000, "runs": 2 },
            "by_bot": [{ "name": "reviewer", "tokens": 41_000, "runs": 2 }],
            "by_start": [{ "name": null, "tokens": 41_000, "runs": 2 }],
            "by_card": [{ "card": 61, "title": "Export", "tokens": 41_000, "runs": 2 }],
            "week": [{ "from_ms": 5, "tokens": 41_000, "runs": 2 }],
            "failed": 1, "asks": 3, "answered_in_ms": 240_000,
        });
        on_the_wire(&summary, &wire);
    }
}
