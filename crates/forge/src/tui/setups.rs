//! `/setup` (spec §6.3, ADR 23): without a bot, which bots have a setup
//! and where each is; `/setup <bot> later` puts its open setup off. With a
//! bot alone forged starts its setup run, which asks you in that bot's own
//! chat. The lead's is the factory's chat, and you're taken there. Any other
//! bot's has no page (ADR 51, 58), so its setup isn't started from here.
//! Card #132 takes setups away.

use crate::tui::app::{App, Effect, Focus, Request};
use crate::tui::commands::{Ran, Refusal};
use forge::setups::listed;
use forge::text::one_line;
use forge_proto::{LEAD_CHAT, SetupList};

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
    /// The lead's setup run started.
    Started,
    Failed(String),
}

/// `/setup [bot]`.
pub(crate) fn command(app: &mut App, args: &[&str]) -> Ran {
    let call = match args {
        [] => SetupCall::List,
        [bot] => {
            let bot = bot.trim_start_matches('@');
            if app.lead() != Some(bot) {
                app.note(&no_page(bot));
                return Ok(Vec::new());
            }
            SetupCall::Start(bot.to_string())
        }
        [bot, "later"] => SetupCall::Later(bot.trim_start_matches('@').to_string()),
        _ => return Err(Refusal::Words),
    };
    Ok(vec![Effect::Request(Request::Setup(call))])
}

/// Why `bot`'s setup doesn't start here, and where it does.
fn no_page(bot: &str) -> String {
    let bot = one_line(bot);
    format!(
        "{bot}'s setup asks in a chat that has no page here: run `forge setup {bot}` in a shell"
    )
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
            // It asks you there: you're taken there, once forged said it
            // started it.
            SetupMsg::Started => self.go_to_chat(LEAD_CHAT, Focus::Typing),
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
    use crate::tui::app::{Msg, Screen};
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

    fn last_said(app: &App) -> &str {
        &app.entries().last().expect("something said").text
    }

    /// `/setup` lists, `/setup <lead>` asks forged to start it; nothing
    /// else does.
    #[test]
    fn setup_lists_starts_the_leads_or_puts_one_off() {
        let mut app = with_bots();
        assert_eq!(called(&typed(&mut app, "/setup")), [SetupCall::List]);
        assert_eq!(
            called(&typed(&mut app, "/setup @lead")),
            [SetupCall::Start("lead".into())]
        );
        assert_eq!(
            called(&typed(&mut app, "/setup developer later")),
            [SetupCall::Later("developer".into())]
        );
        assert!(called(&typed(&mut app, "/setup developer qa")).is_empty());
    }

    /// No page shows the chat it would ask you in, so it says so in a line
    /// and nothing starts.
    #[test]
    fn another_bots_setup_isnt_started_where_you_couldnt_answer_it() {
        let mut app = with_bots();
        assert!(called(&typed(&mut app, "/setup @developer")).is_empty());
        assert_eq!(
            last_said(&app),
            "developer's setup asks in a chat that has no page here: \
             run `forge setup developer` in a shell"
        );
    }

    /// Started, you're taken to where the lead asks you; listed, each says
    /// how to go on; refused, forged's words are said.
    #[test]
    fn what_forged_said_is_shown_where_you_answer() {
        let mut app = with_bots();
        app.show(Screen::Knowledge, Focus::Within);
        app.update(Msg::Setup(SetupMsg::Started));
        assert_eq!((app.screen, &*app.current), (Screen::Chat, LEAD_CHAT));
        assert_eq!(app.focus(), Focus::Typing);

        let list = SetupList {
            setups: vec![SetupInfo {
                bot: "developer".into(),
                skill: "dev-setup".into(),
                state: SetupState::Waiting,
                run: None,
            }],
        };
        app.update(Msg::Setup(SetupMsg::Listed(list)));
        let said = last_said(&app);
        assert!(said.contains("`/setup developer` starts it"), "{said}");

        app.update(Msg::Setup(SetupMsg::Failed(
            "lead's setup is under way".into(),
        )));
        assert_eq!(last_said(&app), "lead's setup is under way");
    }
}
