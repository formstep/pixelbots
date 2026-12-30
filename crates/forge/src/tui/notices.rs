//! Forge's notices about asks in chat, made compact (mockup `Main`: one
//! muted line each). forged stores each with the approval it asks or
//! answers beside its text, which says everything for the CLI and for bots,
//! and tells how that ask ended; the TUI keys on those, never on the words.
//! It shows what an ask asks in a line, and nothing a card on screen or the
//! answer below says already. A plain yes leaves no line until the details
//! show ([`leaves_no_line`]). Every other notice is shown as it is.

use super::app::App;
use super::messages::Entry;
use forge::text::clean;
use forge_proto::{ApprovalKind, ApprovalNotice, AskEnded, Ending, GrantScope};

/// What the chat shows of a notice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    pub text: String,
    pub command: Command,
}

/// How much shows of the command a notice names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Whole,
    /// Its first row, cut with `…`: what became of it matters more by now.
    FirstRow,
}

impl Shown {
    fn whole(text: String) -> Self {
        Self {
            text,
            command: Command::Whole,
        }
    }
}

impl App {
    /// What the chat shows for the entry at `index` of the open chat if
    /// it is a notice: its text, shortened, or `None` for nothing, when a
    /// card on screen or the answer below says it already, or it's of an ask
    /// that leaves no line.
    pub fn notice(&self, index: usize) -> Option<Shown> {
        let entries = self.entries();
        let entry = entries.get(index)?;
        let Some(about) = &entry.approval else {
            return Some(Shown::whole(entry.text.clone()));
        };
        let ended = self.asks.ended(about.id());
        let folds = !self.details.shown();
        if folds && ended.is_some_and(leaves_no_line) {
            return None;
        }
        let text = match about {
            ApprovalNotice::Asks { id, what } => {
                // Its card is on screen, or you just answered on it.
                if self.card().is_some_and(|card| card.id == *id) || self.asks.answering(*id) {
                    return None;
                }
                if ended.is_none() && self.asks.get(*id).is_some() {
                    let waits = format!("{what} · waits for you · ^o shows it");
                    return Some(Shown::whole(waits));
                }
                if answered(*id, &entries[index + 1..]) {
                    return None;
                }
                match ended.and_then(ending) {
                    Some(ending) => format!("{what} · {ending}"),
                    None => what.clone(),
                }
            }
            ApprovalNotice::Answers { .. } => line(&entry.text),
        };
        let command = if folds && ended.is_some_and(names_what_was_asked) {
            Command::FirstRow
        } else {
            Command::Whole
        };
        Some(Shown { text, command })
    }
}

/// Whether an ask that `ended` so leaves no line with the details off: a
/// plain yes, as what came of it stands there anyway, and an ask Forge took
/// back itself, as you did nothing. All else is worth reading again: a no,
/// what ended without you, what you keep or trust from now on, what you
/// changed, and what you said to a bot.
fn leaves_no_line(ended: AskEnded) -> bool {
    let plain = match ended.how {
        Ending::Superseded => return true,
        Ending::Expired => false,
        Ending::Answered { answer, edited } => {
            !edited && matches!(answer, GrantScope::Once | GrantScope::Run)
        }
    };
    match ended.kind {
        ApprovalKind::Permission | ApprovalKind::Budget | ApprovalKind::RunStart => plain,
        ApprovalKind::Gate
        | ApprovalKind::Interrupted
        | ApprovalKind::Proposal
        | ApprovalKind::Trust
        | ApprovalKind::Reconnect
        | ApprovalKind::Escalation
        | ApprovalKind::Mention
        | ApprovalKind::SkillChange
        | ApprovalKind::McpTools
        | ApprovalKind::Brief
        | ApprovalKind::Term
        | ApprovalKind::Decision
        | ApprovalKind::Done
        | ApprovalKind::Question => false,
    }
}

/// How an ask `ended`, at the end of its own line where no line of your
/// answer follows: without it, it would read as one that still waits. A
/// mention asks for nothing but to be seen.
fn ending(ended: AskEnded) -> Option<&'static str> {
    if ended.kind == ApprovalKind::Mention {
        return None;
    }
    Some(match ended.how {
        Ending::Answered {
            answer: GrantScope::Deny,
            ..
        } => "you said no",
        Ending::Answered { .. } => "you said yes",
        Ending::Expired => "ended without your answer",
        Ending::Superseded => "Forge took it back",
    })
}

/// Whether the line of an ask that `ended` so names a command by what was
/// asked: one you allowed a rule in, for the run or from now on, names the
/// rule, and all of that counts.
fn names_what_was_asked(ended: AskEnded) -> bool {
    let keeps = matches!(ended.how, Ending::Answered { answer, .. } if answer.keeps());
    ended.kind == ApprovalKind::Permission && !keeps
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
    use crate::tui::messages::Page;
    use forge_proto::EventRecord;
    use serde_json::json;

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

    /// What the line of the entry at `index` says, if it has one.
    fn says(app: &App, index: usize) -> Option<String> {
        app.notice(index).map(|shown| shown.text)
    }

    /// forged says that ask `id` of `kind` ended, as it does.
    fn ends(app: &mut App, id: u64, kind: ApprovalKind, how: Ending) {
        let ended = AskEnded { kind, how };
        app.update(Msg::Event(EventRecord {
            seq: 90,
            factory: "acme".into(),
            ts_ms: 90,
            kind: match how {
                Ending::Answered { .. } => "approval.resolved",
                Ending::Expired => "approval.expired",
                Ending::Superseded => "approval.superseded",
            }
            .into(),
            subject: format!("approval:{id}"),
            data: json!({ "id": id, "ended": ended }),
        }));
    }

    /// Every way an ask can end.
    fn ways() -> Vec<Ending> {
        let mut ways = vec![Ending::Expired, Ending::Superseded];
        for &answer in GrantScope::ALL {
            ways.extend([false, true].map(|edited| Ending::Answered { answer, edited }));
        }
        ways
    }

    /// What the line of an ask that ended so has at its end.
    fn ending_of(kind: ApprovalKind, how: Ending) -> Option<&'static str> {
        let said = match how {
            Ending::Expired => "ended without your answer",
            Ending::Superseded => "Forge took it back",
            Ending::Answered {
                answer: GrantScope::Deny,
                ..
            } => "you said no",
            Ending::Answered { .. } => "you said yes",
        };
        (kind != ApprovalKind::Mention).then_some(said)
    }

    /// Each kind of ask with each answer: its two lines are both there with
    /// the details on, and gone without them only after a plain yes or when
    /// Forge took the ask back.
    #[test]
    fn only_a_plain_yes_and_what_forge_took_back_leave_no_line() {
        let yes = |answer| Ending::Answered {
            answer,
            edited: false,
        };
        let plain = [yes(GrantScope::Once), yes(GrantScope::Run)];
        let of_a_plain_yes = [
            ApprovalKind::Permission,
            ApprovalKind::Budget,
            ApprovalKind::RunStart,
        ];
        for &kind in ApprovalKind::ALL {
            for how in ways() {
                let gone = how == Ending::Superseded
                    || (of_a_plain_yes.contains(&kind) && plain.contains(&how));
                // As it's told while you look, and as a page tells it later.
                let mut live = in_shop();
                asked(&mut live, 1);
                notice(&mut live, 2, "You answered `ls`.", Some(answers(8)));
                for id in [7, 8] {
                    ends(&mut live, id, kind, how);
                }
                let mut read = in_shop();
                let told = live.entries().iter().map(|entry| {
                    let mut m = message(entry.seq.unwrap(), "shop", "forge", "forge", &entry.text);
                    m.approval = entry.approval.clone();
                    m.ended = Some(AskEnded { kind, how });
                    m
                });
                read.update(Msg::History {
                    channel: "shop".into(),
                    page: Page::new(told.collect()),
                });
                for mut app in [live, read] {
                    let shown = [0, 1].map(|index| app.notice(index).is_some());
                    assert_eq!(shown, [!gone; 2], "{kind}, {how:?}");
                    app.switch_details();
                    let whole = |text: &str| Some(Shown::whole(text.into()));
                    let asked = match ending_of(kind, how) {
                        Some(ending) => format!("{CARGO_TEST} · {ending}"),
                        None => CARGO_TEST.into(),
                    };
                    assert_eq!(app.notice(0), whole(&asked), "{kind}, {how:?}");
                    assert_eq!(app.notice(1), whole("you answered `ls`"));
                }
            }
        }
    }

    /// What you allow from now on is whole, and so is a line of nothing
    /// that was asked to run.
    #[test]
    fn a_line_that_stays_has_the_first_row_of_what_was_asked() {
        let answered = |answer, edited| Ending::Answered { answer, edited };
        for (kind, how, command) in [
            (
                ApprovalKind::Permission,
                answered(GrantScope::Deny, false),
                Command::FirstRow,
            ),
            (
                ApprovalKind::Permission,
                answered(GrantScope::Once, true),
                Command::FirstRow,
            ),
            (ApprovalKind::Permission, Ending::Expired, Command::FirstRow),
            (
                ApprovalKind::Permission,
                answered(GrantScope::Run, true),
                Command::Whole,
            ),
            (
                ApprovalKind::Permission,
                answered(GrantScope::Mac, false),
                Command::Whole,
            ),
            (
                ApprovalKind::Permission,
                answered(GrantScope::Team, false),
                Command::Whole,
            ),
            (
                ApprovalKind::Trust,
                answered(GrantScope::Once, false),
                Command::Whole,
            ),
        ] {
            let mut app = in_shop();
            asked(&mut app, 1);
            ends(&mut app, 7, kind, how);
            let shown = app.notice(0).expect("a line");
            assert_eq!(shown.command, command, "{kind}, {how:?}");
        }
    }

    /// Ended is ended, though the list of what waits hasn't come again.
    #[test]
    fn an_ask_answered_elsewhere_isnt_said_to_wait_any_more() {
        let mut app = in_shop();
        asked(&mut app, 1);
        let first = ask(6, "shop", "cargo fmt", &["cargo fmt"]);
        show(
            &mut app,
            vec![first, ask(7, "shop", "cargo test", &["cargo test"])],
        );
        assert!(says(&app, 0).is_some_and(|line| line.contains("waits for you")));
        ends(&mut app, 7, ApprovalKind::Permission, Ending::Expired);
        let ended = format!("{CARGO_TEST} · ended without your answer");
        assert_eq!(says(&app, 0), Some(ended));
    }

    /// Your answer's line says it, so the ask's own has nothing to add.
    #[test]
    fn an_ask_with_a_line_of_your_answer_doesnt_say_how_it_ended_too() {
        let mut app = in_shop();
        asked(&mut app, 1);
        let no = "You denied `cargo test`; developer is told nothing ran.";
        notice(&mut app, 2, no, Some(answers(7)));
        let how = Ending::Answered {
            answer: GrantScope::Deny,
            edited: false,
        };
        ends(&mut app, 7, ApprovalKind::Permission, how);
        for _ in ["off", "on"] {
            assert_eq!(app.notice(0), None);
            assert!(says(&app, 1).is_some_and(|line| line.starts_with("you denied")));
            app.switch_details();
        }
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
            says(&app, 0).as_deref(),
            Some("developer asks to run `cargo test` · waits for you · ^o shows it")
        );
        let command = app.notice(0).map(|shown| shown.command);
        assert_eq!(command, Some(Command::Whole), "what waits is whole");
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
            says(&app, 1).as_deref(),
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
            says(&app, 1).as_deref(),
            Some("you let run #1 go on: 2 more tool calls")
        );
        assert_eq!(app.notice(2), None, "answered, though by no run");
        assert_eq!(
            says(&app, 3).as_deref(),
            Some("you trusted it; it applies now")
        );
    }

    #[test]
    fn an_ask_that_ended_without_your_answer_still_shows() {
        let mut app = in_shop();
        asked(&mut app, 1);
        notice(&mut app, 2, "run #1 was cancelled", None);
        assert_eq!(says(&app, 0).as_deref(), Some(CARGO_TEST));
    }

    #[test]
    fn an_answer_to_another_ask_of_the_run_doesnt_hide_this_one() {
        let mut app = in_shop();
        asked(&mut app, 1);
        notice(&mut app, 2, "You allowed `ls` once.", Some(answers(8)));
        show(&mut app, vec![trust_ask(9, forge_proto::TrustChange::New)]);
        assert_eq!(says(&app, 0).as_deref(), Some(CARGO_TEST));
    }

    #[test]
    fn what_an_ask_asks_is_cleaned_like_its_text() {
        let mut app = in_shop();
        let what = "developer asks to run `\u{1b}]0;title\u{7}ls`";
        notice(&mut app, 1, what, Some(asks(7, what)));
        assert_eq!(says(&app, 0).as_deref(), Some("developer asks to run `ls`"));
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
        assert_eq!(says(&app, 0).as_deref(), Some(ASKED));
        assert_eq!(
            says(&app, 1).as_deref(),
            Some("developer reached its time limit (1 minute).")
        );
        assert_eq!(
            says(&app, 2).as_deref(),
            Some("You allowed `cargo test` once.")
        );
    }
}
