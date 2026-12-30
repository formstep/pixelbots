//! The keys of an ask shown in place: a permission ask (spec §8.4), a
//! budget ask (§7.3) or a trust ask (§8.6), and editing an ask's command.

use super::held;
use crate::tui::app::{App, Composer, Editing, Effect, Focus, Request, Screen};
use crate::tui::asks::answers_shown;
use forge::asks::{Act, Answer, answers};
use forge_proto::{Ask, AskTarget, GrantScope, PermissionAsk};
use ratatui::crossterm::event::{KeyCode, KeyEvent};

impl App {
    /// An ask's card has the keys of its answers (see
    /// [`forge::asks::answers`]); arrows, or tab, pick one of them and
    /// `⏎` gives it; `o` shows a mention's message; esc leaves it where it
    /// is (spec §8.4, mockup `QaChat`). A key
    /// held with ctrl or alt is none of them: `^y` and `alt+⏎` are for
    /// writing, and must answer nothing when an ask has the keys.
    pub(in crate::tui) fn card_key(&mut self, key: KeyEvent, id: u64) -> Vec<Effect> {
        let Some(ask) = self.card().map(|a| a.ask.clone()) else {
            return Vec::new();
        };
        if held(key) {
            return Vec::new();
        }
        let gives = |answer: &Answer| match key.code {
            KeyCode::Char(c) => answer.keys.contains(&c),
            KeyCode::Enter => self.asks.picked(id) == Some(answer.act),
            _ => false,
        };
        if let Some(answer) = answers(&ask).iter().find(|a| gives(a)) {
            return self.give(id, &ask, answer);
        }
        match key.code {
            // The way out leaves it where it is.
            KeyCode::Esc if self.screen == Screen::Card => self.back_to_project(),
            KeyCode::Esc => {
                self.forget_mention();
                self.go_out();
            }
            KeyCode::Char('o') => return self.show_mention(id),
            KeyCode::Down | KeyCode::Tab => self.pick_answer(id, &ask, 1),
            KeyCode::Up | KeyCode::BackTab => self.pick_answer(id, &ask, -1),
            _ => {}
        }
        Vec::new()
    }

    /// Move the pick among the answers ask `id`'s card shows.
    fn pick_answer(&mut self, id: u64, ask: &Ask, by: isize) {
        let shown: Vec<Act> = answers_shown(ask).iter().map(|a| a.act).collect();
        self.asks.pick(id, &shown, by);
    }

    /// Give `answer` to ask `id`; one that takes words once you've had a
    /// chance to write them (`saying_no`). One that keeps a rule takes no
    /// edited command.
    fn give(&mut self, id: u64, ask: &Ask, answer: &Answer) -> Vec<Effect> {
        if let Some(why) = &answer.refused {
            self.note(why);
            return Vec::new();
        }
        // Its card says so.
        if self.waits_to_be_read(id, ask, answer.act) {
            return Vec::new();
        }
        let words = matches!(
            answer.act,
            Act::Answer(GrantScope::Deny) | Act::SayWhatsMissing | Act::InWords
        );
        if words && self.say_no(id) {
            return Vec::new();
        }
        let scope = match answer.act {
            Act::Answer(scope) => scope,
            Act::Edit => return self.edit_ask(id, ask),
            // It's nothing without words.
            Act::SayWhatsMissing | Act::InWords => return Vec::new(),
            Act::Pick(choice) => {
                self.forget_mention();
                self.asks.answer(id);
                return vec![Effect::Request(Request::Pick { id, choice })];
            }
        };
        let command = self.edit_for(id).map(String::from);
        if scope.keeps() && command.is_some() {
            self.note("an edited command can be allowed once (1) or denied (n)");
            return Vec::new();
        }
        self.forget_mention();
        self.asks.answer(id);
        if let Ask::Plan(plan) = ask {
            self.asks.makes(id, plan.project.clone());
        }
        vec![Effect::Request(Request::Resolve {
            id,
            answer: scope,
            command,
        })]
    }

    /// Edit what ask `id` asks before you answer: a command in the
    /// composer, from your last edit of it; a skill change's text in your
    /// editor (spec §5.2).
    fn edit_ask(&mut self, id: u64, ask: &Ask) -> Vec<Effect> {
        match ask {
            Ask::Permission(PermissionAsk {
                target: AskTarget::Command { line, .. },
                ..
            }) => {
                let text = self.edit_for(id).unwrap_or(line).into();
                // The prompt is about this ask, not the one you wrote about
                // last, for as long as you're in it.
                self.write_here();
                self.set_draft_aside();
                self.composer = Composer::AskEdit { id, text };
                self.put_keys(Focus::Typing);
                Vec::new()
            }
            Ask::SkillChange(_) | Ask::Brief(_) | Ask::Term(_) | Ask::Decision(_) => {
                vec![Effect::Edit(Editing::Proposal(id))]
            }
            _ => Vec::new(),
        }
    }

    /// Editing an ask's command in the composer: Enter keeps the edit for
    /// the answer you pick next; esc drops it.
    pub(super) fn editing_key(&mut self, key: KeyEvent, id: u64) -> Vec<Effect> {
        match key.code {
            KeyCode::Enter if key.modifiers.is_empty() => {
                let command = self.composer.take().trim().to_string();
                self.asks.edited(id, command);
                self.back_to_the_ask();
            }
            KeyCode::Esc => self.back_to_the_ask(),
            KeyCode::Up | KeyCode::Down => {
                let by = if key.code == KeyCode::Up { -1 } else { 1 };
                self.step_row(by);
            }
            _ => self.write(key),
        }
        Vec::new()
    }

    /// The command is edited: the prompt has your draft again, and the ask
    /// the keys. In a chat it has them over the composer's.
    fn back_to_the_ask(&mut self) {
        self.take_draft_back();
        self.keys_to_the_ask();
    }

    /// The ask has the keys again, now that the prompt is done with it.
    pub(in crate::tui) fn keys_to_the_ask(&mut self) {
        if self.screen != Screen::Chat {
            self.put_keys(Focus::Within);
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::tui::app::{App, CARD_SETTLE, Editing, Effect, Msg, Request};
    use crate::tui::keys::tests::{hint_line, in_shop, press, type_text};
    use forge_proto::{ApprovalInfo, Ask, AskTarget, GrantScope, TrustChange};
    use ratatui::crossterm::event::KeyCode;
    use std::time::Instant;

    /// The asks came, and their card has been on screen long enough to
    /// take keys.
    pub(crate) fn show(app: &mut App, asks: Vec<ApprovalInfo>) {
        app.update(Msg::Asks(asks));
        settle(app);
    }

    /// The card on screen now has been there long enough to take keys.
    pub(crate) fn settle(app: &mut App) {
        let earlier = Instant::now()
            .checked_sub(CARD_SETTLE)
            .expect("the clock is past the settle time");
        app.unseen();
        app.forms_unseen();
        app.drawn(earlier);
    }

    fn resolve(id: u64, answer: GrantScope) -> Effect {
        Effect::Request(Request::Resolve {
            id,
            answer,
            command: None,
        })
    }

    pub(crate) fn ask(id: u64, channel: &str, command: &str, rules: &[&str]) -> ApprovalInfo {
        ApprovalInfo {
            id,
            status: forge_proto::ApprovalStatus::Pending,
            run: Some(1),
            requested_by: "developer".into(),
            channel: Some(channel.into()),
            ask: Ask::Permission(forge_proto::PermissionAsk {
                tool: "run_command".into(),
                target: AskTarget::Command {
                    line: command.into(),
                    asking: vec![command.into()],
                    cwd: "/code/shop".into(),
                    given: Vec::new(),
                },
                reason: Some("check the fix".into()),
                keep: if rules.is_empty() {
                    forge_proto::Keep::OnlyOnce("no rule can keep it".into())
                } else {
                    forge_proto::Keep::Rules(rules.iter().map(ToString::to_string).collect())
                },
            }),
            answer: None,
            said: None,
            created_at_ms: 0,
        }
    }

    pub(crate) fn budget_ask(id: u64, channel: &str) -> ApprovalInfo {
        ApprovalInfo {
            ask: Ask::Budget(forge_proto::BudgetAsk {
                budget: forge_proto::Budget::ToolCalls,
                reached: "its tool-call budget (2 calls)".into(),
                more: "2 more tool calls".into(),
            }),
            ..ask(id, channel, "", &[])
        }
    }

    pub(crate) fn trust_ask(id: u64, change: forge_proto::TrustChange) -> ApprovalInfo {
        ApprovalInfo {
            requested_by: "forge".into(),
            ask: Ask::Trust(forge_proto::TrustAsk {
                path: "bots/developer/bot.toml".into(),
                change,
                sha256: "abc".into(),
                diff: Vec::new(),
                more: 0,
                stale: false,
            }),
            ..ask(id, "shop", "", &[])
        }
    }

    #[test]
    fn a_paste_never_answers_an_ask() {
        let mut app = in_shop();
        show(
            &mut app,
            vec![ask(7, "shop", "cargo test", &["cargo test"])],
        );
        assert!(app.paste("y\n4\n").is_empty());
        assert!(app.card().is_some(), "still asking");
        assert!(app.composer.is_empty());
        // Editing its command, a paste is the command's text.
        press(&mut app, KeyCode::Char('e'));
        assert!(app.paste(" -p shop\n").is_empty());
        assert_eq!(app.composer.text(), "cargo test -p shop ");
    }

    #[test]
    fn an_ask_takes_the_keys_until_answered_or_left() {
        let mut app = in_shop();
        show(
            &mut app,
            vec![ask(7, "shop", "cargo test", &["cargo test"])],
        );
        type_text(&mut app, "hi");
        assert!(
            app.composer.is_empty(),
            "the card has the keys, not the composer"
        );
        assert_eq!(
            press(&mut app, KeyCode::Char('y')),
            [resolve(7, GrantScope::Run)]
        );
        assert!(app.card().is_none(), "answered: its card goes");
        for (key, answer) in [
            ('1', GrantScope::Once),
            ('2', GrantScope::Run),
            ('3', GrantScope::Mac),
            ('4', GrantScope::Team),
        ] {
            let mut app = in_shop();
            show(
                &mut app,
                vec![ask(7, "shop", "cargo test", &["cargo test"])],
            );
            assert_eq!(press(&mut app, KeyCode::Char(key)), [resolve(7, answer)]);
        }
        let mut app = in_shop();
        show(
            &mut app,
            vec![ask(7, "shop", "cargo test", &["cargo test"])],
        );
        press(&mut app, KeyCode::Esc);
        assert!(app.card().is_some(), "it stays where it is");
        for key in ['1', '2', '3', '4', 'y', 'n', 'e'] {
            assert_eq!(press(&mut app, KeyCode::Char(key)), [], "{key}");
        }
        assert!(app.composer.is_empty());
        press(&mut app, KeyCode::Enter);
        assert_eq!(
            press(&mut app, KeyCode::Char('1')),
            [resolve(7, GrantScope::Once)],
            "back in, it has the keys again"
        );
    }

    #[test]
    fn an_edited_command_goes_with_the_answer() {
        let mut app = in_shop();
        show(
            &mut app,
            vec![ask(7, "shop", "cargo test", &["cargo test"])],
        );
        press(&mut app, KeyCode::Char('e'));
        assert_eq!(app.composer.text(), "cargo test");
        type_text(&mut app, " -p shop");
        press(&mut app, KeyCode::Enter);
        assert!(app.composer.is_empty());
        let edited = Effect::Request(Request::Resolve {
            id: 7,
            answer: GrantScope::Once,
            command: Some("cargo test -p shop".into()),
        });
        assert_eq!(
            press(&mut app, KeyCode::Char('1')),
            std::slice::from_ref(&edited)
        );

        // forged refuses it: the card comes back with your edit, so the
        // same key never allows the command as the bot asked it.
        app.update(Msg::Answered {
            id: 7,
            reply: Err("the edited command can't be run".into()),
        });
        settle(&mut app);
        assert_eq!(press(&mut app, KeyCode::Char('1')), [edited]);

        app.update(Msg::Asks(Vec::new()));
        assert_eq!(app.edit_for(7), None, "the edit goes with its ask");
    }

    #[test]
    fn a_key_pressed_as_a_card_appears_is_typed() {
        let mut app = in_shop();
        app.update(Msg::Asks(vec![ask(7, "shop", "rm -rf x", &["rm -rf x"])]));
        assert_eq!(press(&mut app, KeyCode::Char('y')), [], "not drawn yet");
        assert_eq!(app.composer.text(), "y");

        let mut app = in_shop();
        app.update(Msg::Asks(vec![ask(7, "shop", "rm -rf x", &["rm -rf x"])]));
        app.drawn(Instant::now());
        assert_eq!(press(&mut app, KeyCode::Char('y')), [], "only just drawn");
        assert_eq!(app.composer.text(), "y");
    }

    #[test]
    fn an_answer_without_a_reply_gives_its_card_back_on_reconnect_or_asks() {
        let mut app = in_shop();
        show(&mut app, vec![ask(7, "shop", "ls", &["ls"])]);
        press(&mut app, KeyCode::Char('1'));
        assert!(app.card().is_none());
        app.update(Msg::Connected {
            daemon: "0.1.0".into(),
            factory: "acme".into(),
        });
        assert_eq!(app.card().map(|a| a.id), Some(7), "after a reconnect");

        settle(&mut app);
        press(&mut app, KeyCode::Char('1'));
        app.put_keys(crate::tui::app::Focus::Typing);
        type_text(&mut app, "/asks");
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.card().map(|a| a.id), Some(7), "after /asks");
    }

    #[test]
    fn the_next_ask_waits_to_be_seen() {
        let mut app = in_shop();
        show(
            &mut app,
            vec![
                ask(7, "shop", "rm -rf x", &["rm -rf x"]),
                ask(8, "shop", "rm -rf y", &["rm -rf y"]),
            ],
        );
        assert_eq!(
            press(&mut app, KeyCode::Char('y')),
            [resolve(7, GrantScope::Run)]
        );
        assert_eq!(app.card().map(|a| a.id), Some(8));
        assert_eq!(press(&mut app, KeyCode::Char('y')), [], "a double press");
        settle(&mut app);
        assert_eq!(app.card().map(|a| a.id), None, "you're writing now");
    }

    #[test]
    fn an_edited_command_keeps_no_rule() {
        let mut app = in_shop();
        show(
            &mut app,
            vec![ask(7, "shop", "cargo test", &["cargo test"])],
        );
        press(&mut app, KeyCode::Char('e'));
        type_text(&mut app, " -p shop");
        press(&mut app, KeyCode::Enter);
        for key in ['y', '2', '3', '4'] {
            assert!(press(&mut app, KeyCode::Char(key)).is_empty(), "{key}");
        }
        assert_eq!(press(&mut app, KeyCode::Char('1')).len(), 1);
    }

    #[test]
    fn an_ask_no_rule_can_keep_is_allowed_once_or_denied() {
        let mut app = in_shop();
        show(&mut app, vec![ask(7, "shop", "weird", &[])]);
        assert!(press(&mut app, KeyCode::Char('3')).is_empty());
        assert!(press(&mut app, KeyCode::Char('y')).is_empty());
        assert_eq!(press(&mut app, KeyCode::Char('1')).len(), 1);
    }

    #[test]
    fn an_ask_waits_while_you_write_a_message() {
        let mut app = in_shop();
        type_text(&mut app, "ok");
        show(&mut app, vec![ask(7, "shop", "rm -rf x", &["rm -rf x"])]);
        type_text(&mut app, "y");
        assert_eq!(app.composer.text(), "oky", "a typed y answers nothing");
        assert!(
            press(&mut app, KeyCode::Enter)
                .iter()
                .all(|e| !matches!(e, Effect::Request(Request::Resolve { .. })))
        );
    }

    #[test]
    fn a_policy_capped_ask_is_allowed_once_or_denied() {
        let mut app = in_shop();
        let mut capped = ask(7, "shop", "curl x", &["curl …"]);
        if let Ask::Permission(p) = &mut capped.ask {
            p.keep =
                forge_proto::Keep::OnlyOnce("a factory policy asks each time for `curl x`".into());
        }
        show(&mut app, vec![capped]);
        for key in ['2', 'y', '3', '4'] {
            assert!(
                press(&mut app, KeyCode::Char(key)).is_empty(),
                "{key} keeps nothing"
            );
        }
        assert_eq!(
            hint_line(&app),
            "↑/↓ pick · 1 allow once · n deny · e edit · esc back",
            "the footer offers no answer that keeps a rule"
        );
        press(&mut app, KeyCode::Char('n'));
        assert_eq!(
            press(&mut app, KeyCode::Enter),
            [resolve(7, GrantScope::Deny)]
        );
    }

    #[test]
    fn asks_elsewhere_dont_take_the_keys() {
        let mut app = in_shop();
        show(&mut app, vec![ask(7, "all", "cargo test", &["cargo test"])]);
        type_text(&mut app, "y");
        assert_eq!(app.composer.text(), "y");
        assert_eq!(app.waiting(), 1, "it still counts as waiting");
    }

    /// developer mentioned you in `shop`'s chat, in two lines, with an escape.
    pub(crate) fn mention_ask(id: u64) -> ApprovalInfo {
        ApprovalInfo {
            requested_by: "developer".into(),
            ask: Ask::Mention(forge_proto::MentionAsk {
                tainted: false,
                bot: "developer".into(),
                channel: "shop".into(),
                message: None,
                run: 3,
                text: "@you which format?\nCSV or \u{1b}[2JExcel".into(),
            }),
            ..ask(id, "shop", "", &[])
        }
    }

    /// `ask`, a mention, whose words stand in `channel` as `message`.
    pub(crate) fn written_in(
        mut ask: ApprovalInfo,
        channel: &str,
        message: Option<&str>,
    ) -> ApprovalInfo {
        if let Ask::Mention(m) = &mut ask.ask {
            m.channel = channel.into();
            m.message = message.map(String::from);
        }
        ask
    }

    #[test]
    fn a_mention_is_seen_or_dismissed() {
        let mut app = in_shop();
        show(&mut app, vec![mention_ask(8)]);
        assert_eq!(
            hint_line(&app),
            "↑/↓ pick · y seen · n dismiss it · esc back"
        );
        assert!(press(&mut app, KeyCode::Char('3')).is_empty(), "no rule");
        assert!(press(&mut app, KeyCode::Char('e')).is_empty(), "no command");
        for (key, answer) in [('y', GrantScope::Once), ('n', GrantScope::Deny)] {
            let mut app = in_shop();
            show(&mut app, vec![mention_ask(8)]);
            assert_eq!(press(&mut app, KeyCode::Char(key)), [resolve(8, answer)]);
            assert!(app.card().is_none(), "answered: its card goes");
        }
    }

    pub(crate) fn proposal_ask(id: u64) -> ApprovalInfo {
        ApprovalInfo {
            requested_by: "developer".into(),
            ask: Ask::Proposal(forge_proto::ProposalAsk {
                bot: "developer".into(),
                file: "bots/developer/bot.toml".into(),
                rules: vec!["cargo test".into()],
                from_approval: 3,
            }),
            ..ask(id, "shop", "", &[])
        }
    }

    /// A skill change qa proposed (spec §5.2), with its diff.
    pub(crate) fn skill_change_ask(id: u64) -> ApprovalInfo {
        use forge_proto::{DiffKind, DiffLine};
        let line = |kind, line, text: &str| DiffLine {
            kind,
            line,
            text: text.into(),
        };
        ApprovalInfo {
            requested_by: "qa".into(),
            ask: Ask::SkillChange(forge_proto::SkillChangeAsk {
                bot: "qa".into(),
                skill: "test-design".into(),
                file: "skills/test-design/SKILL.md".into(),
                reason: "My first attempt failed on data it didn't create.".into(),
                tainted: false,
                diff: vec![
                    line(DiffKind::Gap, 4, ""),
                    line(DiffKind::Kept, 5, "# Test design"),
                    line(DiffKind::Removed, 6, "One behaviour per test."),
                    line(DiffKind::Added, 6, "Seed the test database first."),
                    line(DiffKind::Added, 7, "    cargo run --bin seed -- --reset"),
                ],
                more: 0,
                stale: false,
            }),
            ..ask(id, "shop", "", &[])
        }
    }

    /// A skill change is accepted or rejected, and its text edited first
    /// in your editor; nothing else answers it.
    #[test]
    fn a_skill_change_is_accepted_rejected_or_edited_first() {
        let mut app = in_shop();
        show(&mut app, vec![skill_change_ask(6)]);
        assert_eq!(
            hint_line(&app),
            "↑/↓ pick · y accept it · e edit it first · n reject it · esc back"
        );
        assert_eq!(
            press(&mut app, KeyCode::Char('e')),
            [Effect::Edit(Editing::Proposal(6))]
        );
        for key in ['2', '3', '4'] {
            assert!(press(&mut app, KeyCode::Char(key)).is_empty(), "{key}");
        }
        for (key, answer) in [('y', GrantScope::Once), ('n', GrantScope::Deny)] {
            let mut app = in_shop();
            show(&mut app, vec![skill_change_ask(6)]);
            assert_eq!(press(&mut app, KeyCode::Char(key)), [resolve(6, answer)]);
        }
    }

    /// A brief is answered as a skill change is: accepted, rejected, or
    /// its text edited first in your editor.
    #[test]
    fn a_brief_is_accepted_rejected_or_edited_first() {
        let brief = |id| {
            let mut a = skill_change_ask(id);
            a.ask = Ask::Brief(forge_proto::BriefAsk {
                bot: "lead".into(),
                name: "csv-export".into(),
                file: "knowledge/briefs/csv-export.md".into(),
                reason: "you asked".into(),
                tainted: false,
                diff: Vec::new(),
                more: 0,
                stale: false,
            });
            a
        };
        let mut app = in_shop();
        show(&mut app, vec![brief(6)]);
        assert_eq!(
            hint_line(&app),
            "↑/↓ pick · y accept it · e edit it first · n reject it · esc back"
        );
        assert_eq!(
            press(&mut app, KeyCode::Char('e')),
            [Effect::Edit(Editing::Proposal(6))]
        );
        for key in ['2', '3', '4'] {
            assert!(press(&mut app, KeyCode::Char(key)).is_empty(), "{key}");
        }
        for (key, answer) in [('y', GrantScope::Once), ('n', GrantScope::Deny)] {
            let mut app = in_shop();
            show(&mut app, vec![brief(6)]);
            assert_eq!(press(&mut app, KeyCode::Char(key)), [resolve(6, answer)]);
        }
    }

    /// Right after "always, shared with the team", its proposal is the
    /// chat's card: accepted or rejected, never kept as a grant.
    #[test]
    fn a_proposal_in_the_chat_is_accepted_or_rejected() {
        let mut app = in_shop();
        show(&mut app, vec![proposal_ask(4)]);
        assert_eq!(
            hint_line(&app),
            "↑/↓ pick · y accept it · n reject it · esc back"
        );
        for key in ['2', '3', '4', 'e'] {
            assert!(press(&mut app, KeyCode::Char(key)).is_empty(), "{key}");
        }
        for (key, answer) in [('y', GrantScope::Once), ('n', GrantScope::Deny)] {
            let mut app = in_shop();
            show(&mut app, vec![proposal_ask(4)]);
            assert_eq!(press(&mut app, KeyCode::Char(key)), [resolve(4, answer)]);
        }
    }

    #[test]
    fn a_trust_ask_applies_or_keeps() {
        let mut app = in_shop();
        show(&mut app, vec![trust_ask(6, TrustChange::Changed)]);
        assert_eq!(
            hint_line(&app),
            "↑/↓ pick · y trust the change · n keep the old version · esc back"
        );
        assert!(press(&mut app, KeyCode::Char('2')).is_empty());
        assert!(press(&mut app, KeyCode::Char('e')).is_empty());
        for (key, answer) in [('y', GrantScope::Once), ('n', GrantScope::Deny)] {
            let mut app = in_shop();
            show(&mut app, vec![trust_ask(6, TrustChange::Changed)]);
            assert_eq!(press(&mut app, KeyCode::Char(key)), [resolve(6, answer)]);
        }
        show(&mut app, vec![trust_ask(7, TrustChange::New)]);
        assert_eq!(
            hint_line(&app),
            "↑/↓ pick · y trust it · n leave it out · esc back"
        );
    }

    #[test]
    fn a_budget_ask_goes_on_or_stops() {
        let mut app = in_shop();
        show(&mut app, vec![budget_ask(5, "shop")]);
        assert_eq!(
            hint_line(&app),
            "↑/↓ pick · y go on with 2 more tool calls · n stop the run · esc back"
        );
        assert!(
            press(&mut app, KeyCode::Char('3')).is_empty(),
            "no rule to keep"
        );
        assert!(
            press(&mut app, KeyCode::Char('e')).is_empty(),
            "nothing to edit"
        );
        press(&mut app, KeyCode::Esc);
        assert_eq!(press(&mut app, KeyCode::Char('n')), [], "you left it");
        for (key, answer) in [('y', GrantScope::Once), ('n', GrantScope::Deny)] {
            let mut app = in_shop();
            show(&mut app, vec![budget_ask(5, "shop")]);
            assert_eq!(press(&mut app, KeyCode::Char(key)), [resolve(5, answer)]);
        }
    }

    /// Asks `asks` are on screen, the first with its card, and the keys are
    /// where a message is written.
    fn asked(asks: Vec<ApprovalInfo>) -> App {
        let mut app = in_shop();
        show(&mut app, asks);
        app
    }

    #[test]
    fn enter_answers_nothing_until_you_pick() {
        for ask in [
            ask(7, "shop", "cargo test", &["cargo test"]),
            ask(7, "shop", "weird", &[]),
            budget_ask(7, "shop"),
            trust_ask(7, TrustChange::New),
            mention_ask(7),
        ] {
            let mut app = asked(vec![ask]);
            assert!(press(&mut app, KeyCode::Enter).is_empty());
            assert!(app.card().is_some(), "still asking");
        }
    }

    #[test]
    fn arrows_pick_an_answer_and_enter_gives_it() {
        for (downs, answer) in [
            GrantScope::Once,
            GrantScope::Run,
            GrantScope::Mac,
            GrantScope::Team,
            GrantScope::Deny,
        ]
        .into_iter()
        .enumerate()
        {
            let mut app = asked(vec![ask(7, "shop", "cargo test", &["cargo test"])]);
            for _ in 0..=downs {
                assert!(
                    press(&mut app, KeyCode::Down).is_empty(),
                    "a pick asks nothing"
                );
            }
            if answer == GrantScope::Deny {
                assert_eq!(press(&mut app, KeyCode::Enter), [], "it takes your words");
            }
            assert_eq!(press(&mut app, KeyCode::Enter), [resolve(7, answer)]);
            assert!(app.card().is_none(), "answered: its card goes");
        }
        // From the end: the last is the edit, and it stops there.
        let mut app = asked(vec![ask(7, "shop", "cargo test", &["cargo test"])]);
        press(&mut app, KeyCode::Up);
        press(&mut app, KeyCode::Down);
        assert!(press(&mut app, KeyCode::Enter).is_empty());
        assert_eq!(app.composer.text(), "cargo test", "edited, not answered");
    }

    #[test]
    fn an_answer_that_isnt_offered_is_never_picked() {
        for key in [KeyCode::Down, KeyCode::Up] {
            for presses in 1..8 {
                let mut app = asked(vec![ask(7, "shop", "weird", &[])]);
                for _ in 0..presses {
                    press(&mut app, key);
                }
                for effect in press(&mut app, KeyCode::Enter) {
                    assert!(
                        effect == resolve(7, GrantScope::Once)
                            || effect == resolve(7, GrantScope::Deny),
                        "{effect:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_picked_answer_that_keeps_a_rule_takes_no_edited_command() {
        let mut app = asked(vec![ask(7, "shop", "cargo test", &["cargo test"])]);
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Char('e'));
        type_text(&mut app, " -p shop");
        press(&mut app, KeyCode::Enter);
        assert!(
            press(&mut app, KeyCode::Enter).is_empty(),
            "what you picked was for the command as it stood"
        );
        for _ in 0..2 {
            press(&mut app, KeyCode::Down);
        }
        assert!(press(&mut app, KeyCode::Enter).is_empty(), "keeps a rule");
        assert!(app.card().is_some());
        press(&mut app, KeyCode::Up);
        let once = Effect::Request(Request::Resolve {
            id: 7,
            answer: GrantScope::Once,
            command: Some("cargo test -p shop".into()),
        });
        assert_eq!(press(&mut app, KeyCode::Enter), [once]);
    }

    #[test]
    fn a_pick_is_for_the_ask_it_was_made_in() {
        let two = || {
            vec![
                ask(7, "shop", "ls", &["ls"]),
                ask(8, "shop", "rm -rf y", &["rm -rf y"]),
            ]
        };
        // The first is answered here.
        let mut app = asked(two());
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Enter);
        settle(&mut app);
        assert_eq!(app.live_card(), Some(8));
        assert!(press(&mut app, KeyCode::Enter).is_empty());
        // Or elsewhere, while you had picked.
        let mut app = asked(two());
        press(&mut app, KeyCode::Down);
        app.update(Msg::Asks(two().split_off(1)));
        settle(&mut app);
        assert_eq!(app.live_card(), Some(8));
        assert!(press(&mut app, KeyCode::Enter).is_empty());
        // Or left, and come back to.
        let mut app = asked(two());
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Enter);
        settle(&mut app);
        assert_eq!(app.live_card(), Some(7));
        assert!(press(&mut app, KeyCode::Enter).is_empty());
    }

    #[test]
    fn a_card_that_just_came_takes_no_pick() {
        let mut app = in_shop();
        app.update(Msg::Asks(vec![ask(7, "shop", "rm -rf x", &["rm -rf x"])]));
        app.drawn(Instant::now());
        press(&mut app, KeyCode::Down);
        assert!(press(&mut app, KeyCode::Enter).is_empty());
        settle(&mut app);
        assert!(press(&mut app, KeyCode::Enter).is_empty(), "nothing picked");
    }

    #[test]
    fn a_card_refused_by_forged_comes_back_with_nothing_picked() {
        let mut app = asked(vec![ask(7, "shop", "ls", &["ls"])]);
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Enter);
        app.update(Msg::Answered {
            id: 7,
            reply: Err("the run is over".into()),
        });
        settle(&mut app);
        assert_eq!(app.live_card(), Some(7));
        assert!(press(&mut app, KeyCode::Enter).is_empty());
    }

    #[test]
    fn moving_around_arrows_move_and_enter_goes_to_the_card() {
        use crate::tui::app::Focus;
        let mut app = in_shop();
        show(&mut app, vec![ask(7, "shop", "ls", &["ls"])]);
        app.put_keys(Focus::Navigating);
        assert!(press(&mut app, KeyCode::Enter).is_empty());
        assert_eq!(app.focus(), Focus::Typing);
        assert!(app.card().is_some(), "answered nothing");
        press(&mut app, KeyCode::Down);
        assert_eq!(
            press(&mut app, KeyCode::Enter),
            [resolve(7, GrantScope::Once)]
        );
    }

    /// While you move around no key picks an answer for the `⏎` after it, and
    /// that `⏎` only goes into the card, even if you'd picked one before.
    #[test]
    fn moving_around_no_key_but_an_answers_own_answers() {
        use crate::tui::app::Focus;
        for keys in [
            [KeyCode::Tab, KeyCode::Enter],
            [KeyCode::BackTab, KeyCode::Enter],
            [KeyCode::Down, KeyCode::Enter],
            [KeyCode::Up, KeyCode::Enter],
        ] {
            for picked in [0, 1] {
                let mut app = in_shop();
                show(&mut app, vec![ask(7, "shop", "ls", &["ls"])]);
                for _ in 0..picked {
                    press(&mut app, KeyCode::Down);
                }
                app.put_keys(Focus::Navigating);
                assert!(!hint_line(&app).contains("give it"), "{keys:?}");
                for key in keys {
                    let effects = press(&mut app, key);
                    let answers =
                        |e: &Effect| matches!(e, Effect::Request(Request::Resolve { .. }));
                    assert!(!effects.iter().any(answers), "{keys:?}: {effects:?}");
                }
            }
        }
    }

    /// `^y` brings back what `^u` cut, in a shell, and `alt+⏎` starts a new
    /// line here: an ask that has the keys by then isn't answered by them.
    #[test]
    fn a_key_held_with_ctrl_or_alt_answers_nothing() {
        use ratatui::crossterm::event::{KeyEvent, KeyModifiers};
        for held in [KeyModifiers::CONTROL, KeyModifiers::ALT] {
            for picked in [0, 1] {
                for key in ['1', '2', '3', '4', 'y', 'n', 'e']
                    .map(KeyCode::Char)
                    .into_iter()
                    .chain([KeyCode::Enter, KeyCode::Down, KeyCode::Tab])
                {
                    let mut app = asked(vec![ask(7, "shop", "ls", &["ls"])]);
                    for _ in 0..picked {
                        press(&mut app, KeyCode::Down);
                    }
                    let before = app.asks.picked(7);
                    let effects = app.key(KeyEvent::new(key, held));
                    assert!(effects.is_empty(), "{held:?} {key:?}: {effects:?}");
                    assert!(app.card().is_some() && app.composer.is_empty());
                    assert_eq!(app.asks.picked(7), before, "{held:?} {key:?}");
                }
            }
        }
    }

    #[test]
    fn in_waiting_the_arrows_go_from_ask_to_ask_and_pick_no_answer() {
        let mut app = in_shop();
        show(
            &mut app,
            vec![
                ask(7, "shop", "ls", &["ls"]),
                ask(8, "shop", "pwd", &["pwd"]),
            ],
        );
        app.open_waiting();
        settle(&mut app);
        press(&mut app, KeyCode::Down);
        settle(&mut app);
        assert_eq!(app.live_card(), Some(8));
        assert_eq!(app.asks.picked(8), None);
        let answers = |e: &Effect| matches!(e, Effect::Request(Request::Resolve { .. }));
        assert!(!press(&mut app, KeyCode::Enter).iter().any(answers));
        assert_eq!(app.current, "shop", "it opens where that stands");
    }
}
