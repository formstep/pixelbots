//! Forge's notices about asks in chat, made compact (mockup `Main`: one
//! muted line each). forged stores each with the approval it asks or
//! answers beside its text, which says everything for the CLI and for bots;
//! the TUI keys on that, never on the words. It shows what an ask asks in a
//! line, and nothing a card on screen or the answer below says already.
//! Every other notice is shown as it is.

use super::app::App;
use super::messages::Entry;
use forge::text::clean;
use forge_proto::ApprovalNotice;

impl App {
    /// What the chat shows for the entry at `index` of the open chat if
    /// it is a notice: its text, shortened, or `None` for nothing, when a
    /// card on screen or the answer below says it already.
    pub fn notice(&self, index: usize) -> Option<String> {
        self.notice_in(self.entries(), index)
    }

    /// The same for the entry at `index` of `entries`, those of any place.
    pub fn notice_in(&self, entries: &[Entry], index: usize) -> Option<String> {
        let entry = entries.get(index)?;
        match &entry.approval {
            None => Some(entry.text.clone()),
            Some(ApprovalNotice::Asks { id, what }) => {
                // Its card is on screen, or you just answered on it.
                if self.card().is_some_and(|card| card.id == *id) || self.asks.answering(*id) {
                    None
                } else if self.asks.get(*id).is_some() {
                    Some(format!("{what} · waits for you · /asks shows it"))
                } else if answered(*id, &entries[index + 1..]) {
                    None
                } else {
                    Some(what.clone())
                }
            }
            Some(ApprovalNotice::Answers { .. }) => Some(line(&entry.text)),
        }
    }
}

/// What a notice is about, as the TUI keeps it: what an ask asks quotes a
/// bot, so it is cleaned of terminal escapes like the notice's text.
pub fn taken(about: ApprovalNotice) -> ApprovalNotice {
    match about {
        ApprovalNotice::Asks { id, what } => ApprovalNotice::Asks {
            id,
            what: clean(&what),
        },
        answers @ ApprovalNotice::Answers { .. } => answers,
    }
}

/// Whether your answer to ask `id` is among the `later` entries.
fn answered(id: u64, later: &[Entry]) -> bool {
    later
        .iter()
        .any(|e| e.approval == Some(ApprovalNotice::Answers { id }))
}

/// A notice's sentence as one of chat's lines: ``you allowed `ls` once``.
fn line(sentence: &str) -> String {
    let sentence = sentence.strip_suffix('.').unwrap_or(sentence);
    let mut chars = sentence.chars();
    let first = chars.next().map(|c| c.to_ascii_lowercase());
    first.into_iter().chain(chars).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::app::Msg;
    use crate::tui::app::tests::{message, posted};
    use crate::tui::keys::asks::tests::{ask, budget_ask, show, trust_ask};
    use crate::tui::keys::tests::in_shop;

    /// forged's whole notice of ask 7; the TUI shows what it asks instead.
    const ASKED: &str = "developer asks to run `cargo test` (reason: check my fix). It waits for \
                         your answer: in the TUI, or `forge approval show 7`, then `forge \
                         approval resolve 7 once|deny` (only once: it's a test).";
    const CARGO_TEST: &str = "developer asks to run `cargo test`";
    const BUDGET: &str = "Run #1 of @developer reached its tool-call budget (2 calls). Continue \
                          with 2 more tool calls, or stop it";

    fn asks(id: u64, what: &str) -> ApprovalNotice {
        ApprovalNotice::Asks {
            id,
            what: what.into(),
        }
    }

    fn answers(id: u64) -> ApprovalNotice {
        ApprovalNotice::Answers { id }
    }

    /// Forge's notice in `shop`'s chat about run #1, saying which approval
    /// it asks or answers, if any.
    fn notice(app: &mut App, seq: i64, text: &str, about: Option<ApprovalNotice>) {
        let mut m = message(seq, "shop", "forge", "forge", text);
        m.run_id = Some("run-1".into());
        m.approval = about;
        app.update(posted(seq, &m));
    }

    /// Ask 7, to run `cargo test`.
    fn asked(app: &mut App, seq: i64) {
        notice(app, seq, ASKED, Some(asks(7, CARGO_TEST)));
    }

    #[test]
    fn an_ask_on_a_card_isnt_said_twice() {
        let mut app = in_shop();
        asked(&mut app, 1);
        show(
            &mut app,
            vec![ask(7, "shop", "cargo test", &["cargo test"])],
        );
        assert_eq!(app.notice(0), None, "the card says it");
    }

    #[test]
    fn an_ask_you_just_answered_doesnt_come_back_as_waiting() {
        let mut app = in_shop();
        asked(&mut app, 1);
        show(
            &mut app,
            vec![ask(7, "shop", "cargo test", &["cargo test"])],
        );
        app.asks.answer(7);
        assert!(app.card().is_none(), "the card went with the answer");
        assert_eq!(app.notice(0), None, "forged's reply is on its way");
    }

    #[test]
    fn budget_and_trust_asks_on_a_card_arent_said_twice_either() {
        let mut app = in_shop();
        notice(
            &mut app,
            1,
            &format!("{BUDGET} (approval 5)."),
            Some(asks(5, BUDGET)),
        );
        show(&mut app, vec![budget_ask(5, "shop")]);
        assert_eq!(app.notice(0), None, "the card says it");
    }

    /// One card is on screen at a time.
    #[test]
    fn an_ask_behind_another_has_a_line_that_says_what_shows_it() {
        let mut app = in_shop();
        asked(&mut app, 1);
        let first = ask(6, "shop", "cargo fmt", &["cargo fmt"]);
        show(
            &mut app,
            vec![first, ask(7, "shop", "cargo test", &["cargo test"])],
        );
        assert_eq!(
            app.notice(0).as_deref(),
            Some("developer asks to run `cargo test` · waits for you · /asks shows it")
        );
    }

    #[test]
    fn an_answered_ask_is_one_line_with_the_answer() {
        let mut app = in_shop();
        asked(&mut app, 1);
        notice(
            &mut app,
            2,
            "You allowed `cargo test` for the rest of this run.",
            Some(answers(7)),
        );
        app.update(Msg::Asks(Vec::new()));
        assert_eq!(app.notice(0), None, "the answer below says what was asked");
        assert_eq!(
            app.notice(1).as_deref(),
            Some("you allowed `cargo test` for the rest of this run")
        );
    }

    #[test]
    fn budget_and_trust_answers_are_answers_too() {
        let mut app = in_shop();
        notice(&mut app, 1, BUDGET, Some(asks(5, BUDGET)));
        notice(
            &mut app,
            2,
            "You let run #1 go on: 2 more tool calls.",
            Some(answers(5)),
        );
        // A trust ask belongs to no run.
        let mut trusting = message(3, "shop", "forge", "forge", "(the trust ask)");
        trusting.approval = Some(asks(6, "`bots/developer/bot.toml` changed outside Forge"));
        app.update(posted(3, &trusting));
        let mut trusted = message(
            4,
            "shop",
            "forge",
            "forge",
            "You trusted it; it applies now.",
        );
        trusted.approval = Some(answers(6));
        app.update(posted(4, &trusted));
        app.update(Msg::Asks(Vec::new()));
        assert_eq!(app.notice(0), None);
        assert_eq!(
            app.notice(1).as_deref(),
            Some("you let run #1 go on: 2 more tool calls")
        );
        assert_eq!(app.notice(2), None, "answered, though by no run");
        assert_eq!(
            app.notice(3).as_deref(),
            Some("you trusted it; it applies now")
        );
    }

    #[test]
    fn an_ask_that_ended_without_your_answer_still_shows() {
        let mut app = in_shop();
        asked(&mut app, 1);
        notice(&mut app, 2, "run #1 was cancelled", None);
        assert_eq!(app.notice(0).as_deref(), Some(CARGO_TEST));
    }

    #[test]
    fn an_answer_to_another_ask_of_the_run_doesnt_hide_this_one() {
        let mut app = in_shop();
        asked(&mut app, 1);
        notice(&mut app, 2, "You allowed `ls` once.", Some(answers(8)));
        show(&mut app, vec![trust_ask(9, forge_proto::TrustChange::New)]);
        assert_eq!(app.notice(0).as_deref(), Some(CARGO_TEST));
    }

    #[test]
    fn what_an_ask_asks_is_cleaned_like_its_text() {
        let mut app = in_shop();
        let what = "developer asks to run `\u{1b}]0;title\u{7}ls`";
        notice(&mut app, 1, what, Some(asks(7, what)));
        assert_eq!(app.notice(0).as_deref(), Some("developer asks to run `ls`"));
    }

    #[test]
    fn a_notice_is_never_read_for_what_it_asks() {
        let mut app = in_shop();
        // Words that look like ask 7, its card on screen: they aren't one.
        notice(&mut app, 1, ASKED, None);
        notice(
            &mut app,
            2,
            "developer reached its time limit (1 minute).",
            None,
        );
        notice(&mut app, 3, "You allowed `cargo test` once.", None);
        show(
            &mut app,
            vec![ask(7, "shop", "cargo test", &["cargo test"])],
        );
        assert_eq!(app.notice(0).as_deref(), Some(ASKED));
        assert_eq!(
            app.notice(1).as_deref(),
            Some("developer reached its time limit (1 minute).")
        );
        assert_eq!(
            app.notice(2).as_deref(),
            Some("You allowed `cargo test` once.")
        );
    }
}
