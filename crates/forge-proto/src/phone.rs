//! What a paired phone may call (ADR 42, docs/spec-relay.md §5.4).
//!
//! It limits who reaches bots: a method that isn't listed is refused, also one
//! that's added later. A method joins with the card that shows it on the
//! phone. Who's paired, and the limits on what a call holds, are forged's.
//!
//! What each call and answer looks like is kept in `tests/phone/v1/`, which
//! the app's tests read too.

mod hello;
mod results;
mod signing;

pub use results::{
    RESULT_PICTURE_BYTES, RESULT_PIECE_BYTES, ResultListParams, ResultPictureParams,
    ResultPicturePiece,
};

pub use hello::{
    HelloParams, HelloResult, MIN_PHONE_VERSION, Mismatch, NotPaired, PHONE_VERSION, Pair, Paired,
    Update, WhyNotPaired,
};
pub use signing::{PhoneApproval, SignedAnswer};

use crate::method;

/// What a phone's call does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    /// It changes nothing.
    Read,
    /// It's done once, by its `request_id` (docs/spec-relay.md §5.5).
    Write,
}

/// The methods a phone may call that change nothing.
pub const READS: &[&str] = &[
    method::HELLO,
    method::SUBSCRIBE,
    method::PING,
    method::FACTORY_LIST,
    method::FACTORY_WORK_STATE,
    method::BOT_LIST,
    method::PROJECT_LIST,
    method::CHANNEL_HISTORY,
    method::CHANNEL_PREVIEW,
    method::BOARD_LIST,
    method::BOARD_SHOW,
    method::CARD_SHOW,
    method::RUN_LIST,
    method::RUN_GET,
    method::ROUTINE_LIST,
    method::ROUTINE_HISTORY,
    method::USAGE_SUMMARY,
    method::USAGE_LIMITS,
    // Whether work goes on by itself after a limit, which is all it holds.
    method::SETTINGS_GET,
    method::APPROVAL_LIST,
    method::APPROVAL_GET,
    method::RESULT_LIST,
    method::RESULT_PICTURE,
];

/// The methods a phone may call that change something.
pub const WRITES: &[&str] = &[
    method::FACTORY_PAUSE,
    method::FACTORY_RESUME,
    method::CHANNEL_POST,
    method::RUN_CANCEL,
    // Which asks, and which of them signed, is forged's to say.
    method::APPROVAL_RESOLVE,
    method::QUESTION_ANSWER,
];

/// What a phone's call of `method` does; `None` if it may not call it.
pub fn access(method: &str) -> Option<Access> {
    if READS.contains(&method) {
        Some(Access::Read)
    } else if WRITES.contains(&method) {
        Some(Access::Write)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MacSettings;

    /// Both lists once more, by the names on the wire: whoever lets a phone
    /// do more says so here too.
    #[test]
    fn a_phone_may_call_these_and_no_others() {
        let reads = [
            "session.hello",
            "session.subscribe",
            "session.ping",
            "factory.list",
            "factory.work_state",
            "bot.list",
            "project.list",
            "channel.history",
            "channel.preview",
            "board.list",
            "board.show",
            "card.show",
            "run.list",
            "run.get",
            "routine.list",
            "routine.history",
            "usage.summary",
            "usage.limits",
            "settings.get",
            "approval.list",
            "approval.get",
            "result.list",
            "result.picture",
        ];
        let writes = [
            "factory.pause",
            "factory.resume",
            "channel.post",
            "run.cancel",
            "approval.resolve",
            "question.answer",
        ];
        for &name in method::ALL {
            let may = if reads.contains(&name) {
                Some(Access::Read)
            } else if writes.contains(&name) {
                Some(Access::Write)
            } else {
                None
            };
            assert_eq!(access(name), may, "{name}");
        }
        assert_eq!(READS.len(), reads.len());
        assert_eq!(WRITES.len(), writes.len());
        assert!(method::ALL.len() > 80, "the walk is over all of them");
    }

    #[test]
    fn what_is_no_method_is_refused() {
        for name in [
            "",
            "run",
            "run.",
            "run.*",
            "run.list ",
            " run.list",
            "Run.List",
            "run.list\0",
            "session.unsubscribe",
            "channel.list",
            "card.comment",
            "phone.pair.start",
            "phone.remove",
            "phone.set",
        ] {
            assert_eq!(access(name), None, "{name:?}");
        }
    }

    /// All that `settings.get` answers reaches a phone, so this fails for a
    /// setting that's added: decide first whether a phone may read it, and if
    /// not, give the phone the switch another way.
    #[test]
    fn of_this_macs_settings_a_phone_reads_the_switch_alone() {
        let all = MacSettings {
            go_on_after_limit: true,
        };
        let wire = serde_json::to_value(all).expect("JSON");
        assert_eq!(wire, serde_json::json!({ "go_on_after_limit": true }));
        assert_eq!(access(method::SETTINGS_GET), Some(Access::Read));
        assert_eq!(access(method::SETTINGS_SET), None);
    }
}
