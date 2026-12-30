//! `settings.*`: what you set on this Mac that forged goes by, not only a
//! client. It's in no factory's files, so no bot can change it. A phone reads
//! [`MacSettings`]; how many bots work at once has methods of its own, which
//! no phone may call.

use serde::{Deserialize, Serialize};

/// This Mac's settings: what both `settings.get` and `settings.set` answer,
/// and what `settings.set` takes, whole.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MacSettings {
    /// Whether work that stopped at your Claude limit goes on by itself once
    /// it resets, or asks you first.
    pub go_on_after_limit: bool,
}

/// How many of a factory's bots work at once on this Mac: what both
/// `settings.bots_at_once.*` answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotsAtOnce {
    /// The number that holds now: yours, or else what `forge.toml` says.
    pub runs: u32,
    /// The highest you can set; the lowest is 1.
    pub most: u32,
    /// Why the number kept on this Mac isn't the one that holds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BotsAtOnceSetParams {
    #[serde(default)]
    pub factory: Option<String>,
    pub runs: u32,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{on_the_wire, read, refused};
    use crate::{method, phone};
    use serde_json::json;

    #[test]
    fn a_setting_is_on_or_off_and_never_left_out() {
        for on in [true, false] {
            let settings = MacSettings {
                go_on_after_limit: on,
            };
            on_the_wire(&settings, &json!({ "go_on_after_limit": on }));
        }
        refused::<MacSettings>(json!({}));
        refused::<MacSettings>(json!({ "go_on_after_limit": "on" }));
        refused::<MacSettings>(json!({ "go_on_after_limit": true, "for": "developer" }));
    }

    #[test]
    fn bots_at_once_is_a_whole_number_for_a_factory() {
        let set = BotsAtOnceSetParams {
            factory: Some("acme".into()),
            runs: 2,
        };
        on_the_wire(&set, &json!({ "factory": "acme", "runs": 2 }));
        let only = read::<BotsAtOnceSetParams>(json!({ "runs": 2 }));
        assert_eq!(only.factory, None);
        for wrong in [
            json!({}),
            json!({ "runs": -1 }),
            json!({ "runs": 1.5 }),
            json!({ "runs": "2" }),
            json!({ "runs": 2, "for": "developer" }),
        ] {
            refused::<BotsAtOnceSetParams>(wrong);
        }
        let mut now = BotsAtOnce {
            runs: 4,
            most: 6,
            problem: None,
        };
        on_the_wire(&now, &json!({ "runs": 4, "most": 6 }));
        now.problem = Some("why".into());
        on_the_wire(&now, &json!({ "runs": 4, "most": 6, "problem": "why" }));
    }

    #[test]
    fn a_paired_phone_may_not_switch_this_macs_settings() {
        for method in [
            method::SETTINGS_SET,
            method::BOTS_AT_ONCE_GET,
            method::BOTS_AT_ONCE_SET,
        ] {
            assert_eq!(phone::access(method), None, "{method}");
        }
    }
}
