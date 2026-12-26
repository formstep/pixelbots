//! `/setup` (spec §6.3, ADR 23): without a bot, which bots have a setup
//! and where each is; with one, forged starts its setup run, and you're
//! taken to where it asks you; `/setup <bot> later` puts its open setup
//! off. The lead asks in the factory's chat, and any other bot in the
//! `setup` view of its page, which is there while its setup is open.

use crate::tui::app::{App, Effect, Focus, Request, Screen};
use crate::tui::commands::{Ran, Refusal};
use crate::tui::places::{Place, View};
use forge::setups::listed;
use forge_proto::{LEAD_CHAT, MessageInfo, SetupList, SetupState};

const HOW: &str = "/setup";

/// A call for `/setup`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SetupCall {
    List,
    /// Which bot's setup is open, for its page; nothing is said of it.
    Open,
    Start(String),
    Later(String),
}

/// What forged said of it.
#[derive(Debug, Clone)]
pub enum SetupMsg {
    Listed(SetupList),
    /// The same, asked for by [`SetupCall::Open`]; none if it couldn't be
    /// read, which leaves what was known.
    Open(Option<SetupList>),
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
            SetupMsg::Open(list) => {
                if let Some(list) = list {
                    self.setups_are(&list);
                }
                Vec::new()
            }
            SetupMsg::Listed(list) => {
                self.setups_are(&list);
                for line in listed(&list, HOW) {
                    self.note(&line);
                }
                Vec::new()
            }
            // You're taken to where it asks you, where forged said it
            // started it.
            SetupMsg::Started(bot) => {
                let leads = self.lead() == Some(bot.as_str());
                self.setup_open = Some(bot.clone());
                if leads {
                    return self.go_to_chat(LEAD_CHAT, Focus::Typing);
                }
                self.go_to_view(&Place::Bot(bot), Some(View::Setup), Focus::Typing)
            }
            SetupMsg::Failed(why) => {
                self.note(&why);
                Vec::new()
            }
        }
    }

    /// Only one bot's setup is open at a time.
    fn setups_are(&mut self, list: &SetupList) {
        let open = list.setups.iter().find(|s| s.state == SetupState::Started);
        let open = open.map(|s| s.bot.clone());
        let was = std::mem::replace(&mut self.setup_open, open);
        if let Some(over) = was.filter(|was| self.setup_open.as_ref() != Some(was)) {
            self.keep_answer_to_setup(&over);
        }
    }

    /// The bot whose setup's chat is on screen.
    pub fn setup_shown(&self) -> Option<&str> {
        let chat = self.current.strip_prefix('@');
        chat.filter(|_| self.screen == Screen::Chat)
    }

    /// The bot whose setup what you write here answers: its chat is on
    /// screen and the setup still open.
    pub fn setup_answered(&self) -> Option<&str> {
        let open = |bot: &&str| self.setup_open.as_deref() == Some(*bot);
        self.setup_shown().filter(open)
    }

    /// Whether `bot`'s page has the view of its setup: while that's open,
    /// and afterwards until you leave it. The lead asks in the factory's chat.
    pub fn shows_setup_of(&self, bot: &str) -> bool {
        let open = self.setup_open.as_deref() == Some(bot) && self.lead() != Some(bot);
        open || self.setup_shown() == Some(bot)
    }

    /// forged says in a bot's own chat when its setup starts, ends or is put
    /// off, also from the command line: then which one is open is asked anew.
    pub(super) fn setup_heard(message: &MessageInfo) -> Option<Effect> {
        let said = message.author_kind == "forge";
        let own = said && (message.channel.starts_with('@') || message.channel == LEAD_CHAT);
        own.then_some(Effect::Request(Request::Setup(SetupCall::Open)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::app::Msg;
    use crate::tui::keys::tests::{press, type_text, with_bots};
    use forge_proto::SetupInfo;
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

    /// developer's setup, as forged lists it.
    fn developers(state: SetupState) -> SetupList {
        SetupList {
            setups: vec![SetupInfo {
                bot: "developer".into(),
                skill: "dev-setup".into(),
                state,
                run: None,
            }],
        }
    }

    fn started(bot: &str) -> App {
        let mut app = with_bots();
        app.update(Msg::Setup(SetupMsg::Started(bot.into())));
        app
    }

    fn developer() -> Place {
        Place::Bot("developer".into())
    }

    /// Where a message written now goes.
    fn goes_to(app: &mut App) -> String {
        app.composer = "lead: every PR needs tests".into();
        app.outgoing().expect("it can be sent").channel
    }

    /// Started, you're taken to where it asks you: the view its page has as
    /// long as its setup is open, and for the lead the factory's chat.
    #[test]
    fn a_started_setup_is_answered_on_its_bots_page() {
        let mut app = started("developer");
        assert_eq!(app.place_lit(), developer());
        assert_eq!(app.view_lit(), Some(View::Setup));
        assert_eq!(app.focus, Focus::Typing);
        let views = [View::Work, View::Memory, View::Setup];
        assert_eq!(app.views_of(&developer()), views);
        assert_eq!(goes_to(&mut app), "@developer");

        // Left, it's still there, and the other views write to the
        // factory's chat.
        app.composer = crate::tui::composer::Composer::default();
        app.go_to_view(&developer(), Some(View::Work), Focus::Typing);
        assert_eq!(app.views_of(&developer()), views);
        assert_eq!(goes_to(&mut app), LEAD_CHAT);

        let app = started("lead");
        assert_eq!(app.place_lit(), Place::Factory);
        assert_eq!(app.view_lit(), Some(View::Chat));
        let lead = Place::Bot("lead".into());
        assert_eq!(app.views_of(&lead), [View::Work, View::Memory]);
    }

    /// Over, its view stays until you leave it. What you had begun to write
    /// stays in the prompt, and goes to the factory's chat if you send it.
    #[test]
    fn a_setup_that_is_over_leaves_the_header_once_you_leave_it() {
        for over in [SetupState::Done, SetupState::Waiting] {
            let mut app = started("developer");
            type_text(&mut app, "every PR");
            app.update(Msg::Setup(SetupMsg::Open(Some(developers(over)))));
            assert_eq!(app.view_lit(), Some(View::Setup), "{over:?}");
            assert_eq!(app.composer.text(), "every PR", "{over:?}");
            let sends = app.outgoing().expect("it can be sent");
            assert_eq!(sends.channel, LEAD_CHAT, "{over:?}");
            assert_eq!(sends.bot.as_deref(), Some("developer"), "{over:?}");

            app.go_to_place(&Place::Knowledge, Focus::Navigating);
            app.go_to_place(&developer(), Focus::Navigating);
            assert_eq!(app.view_lit(), Some(View::Work), "{over:?}");
            assert_eq!(app.views_of(&developer()), [View::Work, View::Memory]);
            assert_eq!(app.composer.text(), "every PR", "{over:?}");
        }
    }

    /// One that failed to be read changes nothing, and one opened on the
    /// command line is on its bot's page too.
    #[test]
    fn which_setup_is_open_is_what_forged_last_said() {
        let mut app = with_bots();
        app.update(Msg::Setup(SetupMsg::Open(Some(developers(
            SetupState::Started,
        )))));
        assert!(app.views_of(&developer()).contains(&View::Setup));
        app.update(Msg::Setup(SetupMsg::Open(None)));
        assert!(app.views_of(&developer()).contains(&View::Setup));
    }

    /// Listed, each says how to go on; refused, forged's words are said.
    #[test]
    fn what_forged_said_of_setups_is_said_where_you_asked() {
        let mut app = with_bots();
        let list = developers(SetupState::Waiting);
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
