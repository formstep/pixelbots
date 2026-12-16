//! Asks in words (spec §8.4, §7.3, §8.6), the same in the TUI and the CLI.
//! What a bot wrote is cleaned of terminal escapes (spec §16.8).

use crate::text::{clean, place};
use forge_proto::{ApprovalInfo, Ask, AskTarget, TrustAsk, TrustChange};

/// What is asked, in a few words, e.g. ``run `cargo test` `` or
/// `reached its time limit (1 minute)`.
pub fn what(a: &ApprovalInfo) -> String {
    let text = match &a.ask {
        Ask::Permission(p) => match &p.target {
            AskTarget::Command { line, .. } => format!("run `{line}`"),
            AskTarget::File { op, path } => format!("{op} `{path}`"),
            AskTarget::Card { title, .. } => format!("create the card \"{title}\""),
            AskTarget::Comment { card, .. } => format!("comment on card #{card}"),
        },
        Ask::Budget(b) => format!("reached {}", b.reached),
        Ask::Trust(t) => trust_words(t).0,
        Ask::Proposal(p) => format!("proposes {} for the team in {}", p.rules.join(", "), p.file),
        Ask::SkillChange(s) => format!("proposes a change to the skill {}", s.skill),
        Ask::Mention(m) => format!(
            "{}mentioned you in {}: {}",
            mark(m.tainted),
            place(&m.channel),
            first_line(&m.text)
        ),
        Ask::RunStart(r) => format!(
            "{}asks {} for work in {}: {}",
            mark(r.tainted),
            r.bot,
            place(&r.channel),
            first_line(&r.text)
        ),
    };
    clean(&text)
}

/// `! ` for what a run wrote after reading untrusted content (spec §16.1).
fn mark(tainted: bool) -> &'static str {
    if tainted { "! " } else { "" }
}

/// What `once` and `deny` do, for an ask that is only yes or no; `None`
/// for one that is answered otherwise.
pub fn yes_no(ask: &Ask) -> Option<(&'static str, &'static str)> {
    match ask {
        Ask::Budget(_) => Some(("go on", "stop the run")),
        Ask::Mention(_) => Some(("seen", "dismiss it")),
        Ask::RunStart(_) => Some(("start it", "start nothing")),
        Ask::Proposal(_) | Ask::SkillChange(_) => Some(("accept it", "reject it")),
        Ask::Trust(t) => {
            let (_, yes, no) = trust_words(t);
            Some((yes, no))
        }
        Ask::Permission(_) => None,
    }
}

/// The first line of what a bot said, for a one-line summary.
fn first_line(text: &str) -> &str {
    text.lines()
        .find(|l| !l.trim().is_empty())
        .unwrap_or_default()
        .trim()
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

#[cfg(test)]
mod tests {
    use super::*;
    use forge_proto::{ApprovalStatus, Keep, PermissionAsk};

    fn asked(target: AskTarget) -> ApprovalInfo {
        ApprovalInfo {
            id: 3,
            status: ApprovalStatus::Pending,
            run: Some(1),
            requested_by: "qa".into(),
            channel: Some("all".into()),
            ask: Ask::Permission(PermissionAsk {
                tool: "create_card".into(),
                target,
                reason: None,
                keep: Keep::Rules(vec!["board.create_card".into()]),
            }),
            answer: None,
            created_at_ms: 0,
        }
    }

    #[test]
    fn a_board_ask_is_said_in_a_few_cleaned_words() {
        let card = asked(AskTarget::Card {
            project: Some("shop".into()),
            title: "Flaky \u{1b}[31mtest".into(),
        });
        assert_eq!(what(&card), "create the card \"Flaky test\"");
        let comment = asked(AskTarget::Comment {
            card: 4,
            text: "Fixed".into(),
        });
        assert_eq!(what(&comment), "comment on card #4");
    }
}
