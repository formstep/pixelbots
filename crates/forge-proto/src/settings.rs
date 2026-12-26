//! `settings.get` and `settings.set`: what you switched on this Mac that
//! forged goes by, not only a client. They're in no factory's files, so no
//! bot can change them.

use serde::{Deserialize, Serialize};

/// This Mac's settings: what both methods answer, and what `settings.set`
/// takes, whole.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MacSettings {
    /// Whether work that stopped at your Claude limit goes on by itself once
    /// it resets, or asks you first.
    pub go_on_after_limit: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::method;
    use crate::testing::{on_the_wire, refused, what_a_phone_may_call};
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

    /// A paired phone is refused what the relay's spec doesn't list (§5.4).
    #[test]
    fn a_paired_phone_may_not_read_or_switch_this_macs_settings() {
        let listed = what_a_phone_may_call();
        assert!(listed.contains(&method::RUN_CANCEL), "{listed:?}");
        for not in [method::SETTINGS_GET, method::SETTINGS_SET] {
            assert!(!listed.contains(&not), "{listed:?}");
        }
    }
}
