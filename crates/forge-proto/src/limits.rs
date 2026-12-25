//! `usage.limits`: how much of your subscriptions' limits is used (ADR 56),
//! for the factory page. They're the whole Mac's, not a factory's: all your
//! use counts, also outside Forge. The method takes no params.

use serde::{Deserialize, Serialize};

/// `usage.limits`'s reply: what forged last read, given at once. Asking is
/// what makes it read again, when that's a while ago.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UsageLimits {
    /// Whoever's models bots run on: Claude alone for now.
    pub providers: Vec<ProviderLimits>,
}

/// One provider's limits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProviderLimits {
    /// Its name as you know it: `Claude`.
    pub name: String,
    /// What was last read; none until something was.
    pub read: Option<LimitsRead>,
    /// Why the latest try read nothing, in Forge's own words; none if it
    /// did, or while the first is under way.
    pub unread: Option<String>,
}

/// The limits as they were read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LimitsRead {
    pub at_ms: i64,
    /// In the provider's order; empty if it has none for you now.
    pub limits: Vec<UsageLimit>,
}

/// One limit of a subscription.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UsageLimit {
    /// `session`, `week`, `week, Fable`, or the words of one Forge doesn't
    /// know.
    pub name: String,
    /// How much of it is used; 100 or more when it's reached.
    pub percent: u32,
    /// When it starts over, if that was said.
    pub resets_at_ms: Option<i64>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::method;
    use crate::testing::{on_the_wire, refused};
    use serde_json::json;

    #[test]
    fn limits_go_by_provider_with_when_they_were_read() {
        let limits = UsageLimits {
            providers: vec![ProviderLimits {
                name: "Claude".into(),
                read: Some(LimitsRead {
                    at_ms: 7,
                    limits: vec![
                        UsageLimit {
                            name: "session".into(),
                            percent: 47,
                            resets_at_ms: Some(9),
                        },
                        UsageLimit {
                            name: "week, Fable".into(),
                            percent: 100,
                            resets_at_ms: None,
                        },
                    ],
                }),
                unread: Some("Claude Code didn't answer in time".into()),
            }],
        };
        let wire = json!({ "providers": [{
            "name": "Claude",
            "read": { "at_ms": 7, "limits": [
                { "name": "session", "percent": 47, "resets_at_ms": 9 },
                { "name": "week, Fable", "percent": 100, "resets_at_ms": null },
            ] },
            "unread": "Claude Code didn't answer in time",
        }] });
        on_the_wire(&limits, &wire);
        let mut none_yet = wire;
        none_yet["providers"][0]["read"] = json!(null);
        none_yet["providers"][0]["unread"] = json!(null);
        let none_yet: UsageLimits = crate::testing::read(none_yet);
        assert_eq!(none_yet.providers[0].read, None);
    }

    /// What forged leaves out (the account, what a session cost, credits)
    /// has no place on the wire either.
    #[test]
    fn a_limit_has_no_room_for_an_account_or_a_cost() {
        for more in ["account", "email", "total_cost_usd", "extra_usage"] {
            let mut limit = json!({ "name": "session", "percent": 1, "resets_at_ms": null });
            limit[more] = json!("x");
            refused::<UsageLimit>(limit);
            let mut provider = json!({ "name": "Claude", "read": null, "unread": null });
            provider[more] = json!("x");
            refused::<ProviderLimits>(provider);
        }
    }

    /// A paired phone may call what the relay's spec lists (§5.4) and is
    /// refused the rest. This one isn't there until Onur says so.
    #[test]
    fn a_paired_phone_may_not_ask_for_your_limits_yet() {
        let spec = include_str!("../../../docs/spec-relay.md");
        let (_, section) = spec
            .split_once("### 5.4 What a phone may call")
            .expect("the section");
        let listed: Vec<&str> = section
            .lines()
            .filter(|line| line.starts_with("| Read |") || line.starts_with("| Write |"))
            .take(2)
            .flat_map(|line| line.split('`').skip(1).step_by(2))
            .collect();
        for may in [method::USAGE_SUMMARY, method::RUN_CANCEL] {
            assert!(listed.contains(&may), "the list is read: {listed:?}");
        }
        assert!(!listed.contains(&method::USAGE_LIMITS), "{listed:?}");
    }
}
