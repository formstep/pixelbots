//! The keys of an ask shown in place: a permission ask (spec §8.4), a
//! budget ask (§7.3) or a trust ask (§8.6), and editing an ask's command.

use crate::tui::app::{App, Effect, Focus};
use forge_proto::GrantScope;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

impl App {
    /// A permission ask has the keys: answer it, edit its command, or put
    /// it off (spec §8.4, mockup `QaChat`).
    pub(super) fn card_key(&mut self, key: KeyEvent, id: u64) -> Vec<Effect> {
        if self
            .card()
            .is_some_and(|a| a.budget.is_some() || a.trust.is_some())
        {
            return self.yes_no_key(key, id);
        }
        let answer = match key.code {
            KeyCode::Char('1') => GrantScope::Once,
            KeyCode::Char('2' | 'y') => GrantScope::Run,
            KeyCode::Char('3') => GrantScope::Mac,
            KeyCode::Char('4') => GrantScope::Team,
            KeyCode::Char('n') => GrantScope::Deny,
            KeyCode::Char('e') => {
                let command = self.edit_for(id).map(String::from).or_else(|| {
                    self.card()
                        .and_then(|a| a.permission.as_ref())
                        .and_then(|p| p.command.clone())
                });
                if let Some(command) = command {
                    self.editing = Some(id);
                    self.composer = command;
                    self.focus = Focus::Typing;
                }
                return Vec::new();
            }
            KeyCode::Esc => {
                self.later.insert(id);
                return Vec::new();
            }
            _ => return Vec::new(),
        };
        let keeps = self
            .card()
            .and_then(|a| a.permission.as_ref())
            .is_some_and(|p| !p.rules.is_empty() && p.only_once.is_none());
        if matches!(answer, GrantScope::Run | GrantScope::Mac | GrantScope::Team) && !keeps {
            self.note("no rule can keep this; allow it once (1) or deny it (n)");
            return Vec::new();
        }
        let command = self.edit_for(id).map(String::from);
        self.edited = None;
        vec![Effect::Resolve {
            id,
            answer,
            command,
        }]
    }

    /// A budget ask (go on once more, or stop the run, spec §7.3) or a
    /// trust ask (apply the change, or keep the version in force, §8.6).
    fn yes_no_key(&mut self, key: KeyEvent, id: u64) -> Vec<Effect> {
        let answer = match key.code {
            KeyCode::Char('y' | '1') => GrantScope::Once,
            KeyCode::Char('n') => GrantScope::Deny,
            KeyCode::Esc => {
                self.later.insert(id);
                return Vec::new();
            }
            _ => return Vec::new(),
        };
        vec![Effect::Resolve {
            id,
            answer,
            command: None,
        }]
    }

    /// Editing an ask's command in the composer: Enter keeps the edit for
    /// the answer you pick next; esc drops it.
    pub(super) fn editing_key(&mut self, key: KeyEvent) -> Vec<Effect> {
        let Some(id) = self.editing else {
            return Vec::new();
        };
        match key.code {
            KeyCode::Enter => {
                let command = self.composer.trim().to_string();
                self.edited = (!command.is_empty()).then_some((id, command));
                self.editing = None;
                self.composer.clear();
            }
            KeyCode::Esc => {
                self.editing = None;
                self.composer.clear();
            }
            KeyCode::Backspace => {
                self.composer.pop();
            }
            KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.composer.clear();
            }
            KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.composer.push(c);
            }
            _ => {}
        }
        Vec::new()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::tui::app::{App, Effect, Msg};
    use crate::tui::keys::hints;
    use crate::tui::keys::tests::{press, type_text, with_bots};
    use forge_proto::{ApprovalInfo, GrantScope};
    use ratatui::crossterm::event::KeyCode;

    pub(crate) fn ask(id: u64, channel: &str, command: &str, rules: &[&str]) -> ApprovalInfo {
        ApprovalInfo {
            id,
            kind: forge_proto::ApprovalKind::Permission,
            status: forge_proto::ApprovalStatus::Pending,
            run: Some(1),
            requested_by: "developer".into(),
            channel: Some(channel.into()),
            permission: Some(forge_proto::PermissionAsk {
                tool: "run_command".into(),
                command: Some(command.into()),
                asking: vec![command.into()],
                file_op: None,
                path: None,
                cwd: "/code/shop".into(),
                reason: Some("check the fix".into()),
                rules: rules.iter().map(ToString::to_string).collect(),
                only_once: None,
            }),
            budget: None,
            trust: None,
            answer: None,
            created_at_ms: 0,
        }
    }

    pub(crate) fn budget_ask(id: u64, channel: &str) -> ApprovalInfo {
        ApprovalInfo {
            kind: forge_proto::ApprovalKind::Budget,
            permission: None,
            budget: Some(forge_proto::BudgetAsk {
                budget: "tool_calls".into(),
                reached: "its tool-call budget (2 calls)".into(),
                more: "2 more tool calls".into(),
            }),
            ..ask(id, channel, "", &[])
        }
    }

    pub(crate) fn trust_ask(id: u64, change: &str) -> ApprovalInfo {
        ApprovalInfo {
            kind: forge_proto::ApprovalKind::Trust,
            requested_by: "forge".into(),
            permission: None,
            trust: Some(forge_proto::TrustAsk {
                path: "bots/developer/bot.toml".into(),
                change: change.into(),
                sha256: "abc".into(),
            }),
            ..ask(id, "all", "", &[])
        }
    }

    #[test]
    fn an_ask_takes_the_keys_until_answered_or_put_off() {
        let mut app = App::default();
        app.update(Msg::Asks(vec![ask(
            7,
            "all",
            "cargo test",
            &["cargo test"],
        )]));
        type_text(&mut app, "hi");
        assert!(
            app.composer.is_empty(),
            "the card has the keys, not the composer"
        );
        assert_eq!(
            press(&mut app, KeyCode::Char('y')),
            [Effect::Resolve {
                id: 7,
                answer: GrantScope::Run,
                command: None
            }]
        );
        for (key, answer) in [
            ('1', GrantScope::Once),
            ('3', GrantScope::Mac),
            ('4', GrantScope::Team),
            ('n', GrantScope::Deny),
        ] {
            let effects = press(&mut app, KeyCode::Char(key));
            assert_eq!(
                effects,
                [Effect::Resolve {
                    id: 7,
                    answer,
                    command: None
                }]
            );
        }
        press(&mut app, KeyCode::Esc);
        assert!(app.card().is_none(), "put off");
        type_text(&mut app, "hi");
        assert_eq!(app.composer, "hi");
        app.composer.clear();
        type_text(&mut app, "/asks");
        assert_eq!(press(&mut app, KeyCode::Enter), [Effect::LoadAsks]);
        assert!(app.card().is_some(), "/asks brings it back");
    }

    #[test]
    fn an_edited_command_goes_with_the_answer() {
        let mut app = App::default();
        app.update(Msg::Asks(vec![ask(
            7,
            "all",
            "cargo test",
            &["cargo test"],
        )]));
        press(&mut app, KeyCode::Char('e'));
        assert_eq!(app.composer, "cargo test");
        type_text(&mut app, " -p shop");
        press(&mut app, KeyCode::Enter);
        assert!(app.composer.is_empty());
        assert_eq!(
            press(&mut app, KeyCode::Char('1')),
            [Effect::Resolve {
                id: 7,
                answer: GrantScope::Once,
                command: Some("cargo test -p shop".into())
            }]
        );
        assert_eq!(app.edited, None, "an edit is used once");
    }

    #[test]
    fn an_ask_no_rule_can_keep_is_allowed_once_or_denied() {
        let mut app = App::default();
        app.update(Msg::Asks(vec![ask(7, "all", "weird", &[])]));
        assert!(press(&mut app, KeyCode::Char('3')).is_empty());
        assert!(press(&mut app, KeyCode::Char('y')).is_empty());
        assert_eq!(press(&mut app, KeyCode::Char('1')).len(), 1);
    }

    #[test]
    fn an_ask_waits_while_you_write_a_message() {
        let mut app = App::default();
        type_text(&mut app, "ok");
        app.update(Msg::Asks(vec![ask(7, "all", "rm -rf x", &["rm -rf x"])]));
        type_text(&mut app, "y");
        assert_eq!(app.composer, "oky", "a typed y answers nothing");
        assert!(
            press(&mut app, KeyCode::Enter)
                .iter()
                .all(|e| !matches!(e, Effect::Resolve { .. }))
        );
    }

    #[test]
    fn a_policy_capped_ask_is_allowed_once_or_denied() {
        let mut app = App::default();
        let mut capped = ask(7, "all", "curl x", &["curl …"]);
        if let Some(p) = capped.permission.as_mut() {
            p.only_once = Some("a factory policy asks each time for `curl x`".into());
        }
        app.update(Msg::Asks(vec![capped]));
        for key in ['2', 'y', '3', '4'] {
            assert!(
                press(&mut app, KeyCode::Char(key)).is_empty(),
                "{key} keeps nothing"
            );
        }
        assert_eq!(press(&mut app, KeyCode::Char('n')).len(), 1);
    }

    #[test]
    fn asks_elsewhere_dont_take_the_keys() {
        let mut app = App::default();
        app.update(Msg::Asks(vec![ask(
            7,
            "@developer",
            "cargo test",
            &["cargo test"],
        )]));
        type_text(&mut app, "y");
        assert_eq!(app.composer, "y");
        assert_eq!(app.waiting(), 1, "it still counts as waiting");
    }

    #[test]
    fn a_trust_ask_applies_or_keeps() {
        let mut app = with_bots();
        app.update(Msg::Asks(vec![trust_ask(6, "changed")]));
        assert_eq!(
            hints(&app),
            "y trust the change · n keep the old version · esc later"
        );
        assert!(press(&mut app, KeyCode::Char('2')).is_empty());
        assert!(press(&mut app, KeyCode::Char('e')).is_empty());
        assert_eq!(
            press(&mut app, KeyCode::Char('y')),
            [Effect::Resolve {
                id: 6,
                answer: GrantScope::Once,
                command: None
            }]
        );
        assert_eq!(
            press(&mut app, KeyCode::Char('n')),
            [Effect::Resolve {
                id: 6,
                answer: GrantScope::Deny,
                command: None
            }]
        );
        app.update(Msg::Asks(vec![trust_ask(7, "new")]));
        assert_eq!(hints(&app), "y trust it · n leave it out · esc later");
    }

    #[test]
    fn a_budget_ask_goes_on_or_stops() {
        let mut app = with_bots();
        app.update(Msg::Asks(vec![budget_ask(5, "all")]));
        assert_eq!(hints(&app), "y go on · n stop the run · esc later");
        assert!(
            press(&mut app, KeyCode::Char('3')).is_empty(),
            "no rule to keep"
        );
        assert!(
            press(&mut app, KeyCode::Char('e')).is_empty(),
            "nothing to edit"
        );
        assert_eq!(
            press(&mut app, KeyCode::Char('y')),
            [Effect::Resolve {
                id: 5,
                answer: GrantScope::Once,
                command: None
            }]
        );
        assert_eq!(
            press(&mut app, KeyCode::Char('n')),
            [Effect::Resolve {
                id: 5,
                answer: GrantScope::Deny,
                command: None
            }]
        );
        press(&mut app, KeyCode::Esc);
        assert!(app.card().is_none(), "put off");
    }
}
