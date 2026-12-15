//! Asks in words (spec §8.4, §7.3, §8.6), the same in the TUI and the CLI.
//! What a bot wrote is cleaned of terminal escapes (spec §16.8).

use crate::text::clean;
use forge_proto::{ApprovalInfo, Ask, TrustAsk, TrustChange};

/// What is asked, in a few words, e.g. ``run `cargo test` `` or
/// `reached its time limit (1 minute)`.
pub fn what(a: &ApprovalInfo) -> String {
    let text = match &a.ask {
        Ask::Permission(p) => match (&p.command, &p.file_op, &p.path) {
            (Some(c), _, _) => format!("run `{c}`"),
            (None, Some(op), Some(path)) => format!("{op} `{path}`"),
            _ => p.tool.clone(),
        },
        Ask::Budget(b) => format!("reached {}", b.reached),
        Ask::Trust(t) => trust_words(t).0,
        Ask::Proposal(p) => format!("proposes {} for {}", p.rules.join(", "), p.file),
    };
    clean(&text)
}

/// What `once` and `deny` do, for an ask that is only yes or no; `None`
/// for one that is answered otherwise.
pub fn yes_no(ask: &Ask) -> Option<(&'static str, &'static str)> {
    match ask {
        Ask::Budget(_) => Some(("go on", "stop the run")),
        Ask::Trust(t) => {
            let (_, yes, no) = trust_words(t);
            Some((yes, no))
        }
        Ask::Permission(_) | Ask::Proposal(_) => None,
    }
}

/// A trust ask in words (spec §8.6): what happened to the file, then what
/// answering `once` and `deny` does.
pub fn trust_words(ask: &TrustAsk) -> (String, &'static str, &'static str) {
    let path = clean(&ask.path);
    match ask.change {
        TrustChange::New => (
            format!("{path} appeared outside Forge"),
            "trust it",
            "leave it out",
        ),
        TrustChange::Deleted => (
            format!("{path} was deleted outside Forge"),
            "accept the deletion",
            "keep it",
        ),
        TrustChange::Changed => (
            format!("{path} changed outside Forge"),
            "trust the change",
            "keep the old version",
        ),
    }
}
