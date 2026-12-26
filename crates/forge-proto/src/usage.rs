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
    fn what_a_day_used_goes_flat_beside_when_it_began() {
        let used = Used {
            tokens: 41_000,
            runs: 2,
        };
        let summary = UsageSummary {
            daily_tokens: 2_000_000,
            today: used,
            week: vec![UsedInDay { from_ms: 5, used }],
            failed: 1,
            asks: 3,
            answered_in_ms: Some(240_000),
        };
        let wire = json!({
            "daily_tokens": 2_000_000,
            "today": { "tokens": 41_000, "runs": 2 },
            "week": [{ "from_ms": 5, "tokens": 41_000, "runs": 2 }],
            "failed": 1, "asks": 3, "answered_in_ms": 240_000,
        });
        on_the_wire(&summary, &wire);
    }
}
