//! `/setup` (spec §6.3, ADR 23): without a bot, which bots have a setup
//! and where each is; with one, forged starts its setup run, and you're
//! taken to its chat, where it asks you; `/setup <bot> later` puts its open
//! setup off.

use crate::tui::app::{App, Effect, Focus, Request, Screen};
use crate::tui::commands::{Ran, Refusal};
use forge::setups::listed;
use forge_proto::SetupList;

const HOW: &str = "/setup";

/// A call for `/setup`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SetupCall {
    List,
    Start(String),
    Later(String),
}

/// What forged said of it.
#[derive(Debug, Clone)]
pub enum SetupMsg {
    Listed(SetupList),
    /// The bot whose setup run started.
    Started(String),
    Failed(String),
}

/// `/setup [bot]`.
pub(crate) fn command(_: &mut App, args: &[&str]) -> Ran {
    let call = match args {
        [] => SetupCall::List,
        [bot] => SetupCall::Start(bot.trim_start_matches('@').to_string()),
        [bot, "later"] => SetupCall::Later(bot.trim_start_matches('@').to_string()),
        _ => return Err(Refusal::Words),
    };
    Ok(vec![Effect::Request(Request::Setup(call))])
}

impl App {
    pub(crate) fn setup_msg(&mut self, msg: SetupMsg) -> Vec<Effect> {
        match msg {
            SetupMsg::Listed(list) => {
                for line in listed(&list, HOW) {
                    self.note(&line);
                }
                Vec::new()
            }
            // It asks you in its chat: you're taken there, where forged
            // said it started it.
            SetupMsg::Started(bot) => {
                let mut effects = self.show(Screen::Chat, Focus::Typing);
                effects.extend(self.open(&format!("@{bot}")));
                effects
            }
            SetupMsg::Failed(why) => {
                self.note(&why);
                Vec::new()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::app::Msg;
    use crate::tui::keys::tests::{press, type_text, with_bots};
    use forge_proto::{SetupInfo, SetupState};
    use ratatui::crossterm::event::KeyCode;

    fn typed(app: &mut App, text: &str) -> Vec<Effect> {
        type_text(app, text);
        press(app, KeyCode::Enter)
    }

    fn called(effects: &[Effect]) -> Vec<SetupCall> {
        effects
            .iter()
            .filter_map(|e| match e {
                Effect::Request(Request::Setup(call)) => Some(call.clone()),
                _ => None,
            })
            .collect()
    }

    /// `/setup` lists, `/setup <bot>` asks forged to start it; nothing
    /// else does.
    #[test]
    fn setup_lists_or_starts_one_bots() {
        let mut app = with_bots();
        assert_eq!(called(&typed(&mut app, "/setup")), [SetupCall::List]);
        assert_eq!(
            called(&typed(&mut app, "/setup @developer")),
            [SetupCall::Start("developer".into())]
        );
        assert_eq!(
            called(&typed(&mut app, "/setup developer later")),
            [SetupCall::Later("developer".into())]
        );
        assert!(called(&typed(&mut app, "/setup developer qa")).is_empty());
    }

    /// Started, you're taken to its chat, where it asks you; listed, each
    /// says how to go on; refused, forged's words are said.
    #[test]
    fn what_forged_said_is_shown_where_you_answer() {
        let mut app = with_bots();
        app.update(Msg::Setup(SetupMsg::Started("developer".into())));
        assert_eq!(app.current, "@developer");
        assert_eq!(app.screen, Screen::Chat);

        let list = SetupList {
            setups: vec![SetupInfo {
                bot: "developer".into(),
                skill: "dev-setup".into(),
                state: SetupState::Waiting,
                run: None,
            }],
        };
        app.update(Msg::Setup(SetupMsg::Listed(list)));
        let said = &app.entries().last().unwrap().text;
        assert!(said.contains("`/setup developer` starts it"), "{said}");

        app.update(Msg::Setup(SetupMsg::Failed(
            "lead's setup is under way".into(),
        )));
        let said = &app.entries().last().unwrap().text;
        assert_eq!(said, "lead's setup is under way");
    }
}
