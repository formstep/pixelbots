//! Who is where (spec §6.1): the factory's lead, the bots in the open
//! channel, who answers a message there that names none, and which bot a
//! name calls. forged decides each of them when you send; this is what the
//! prompt, the lists and the titles say of it before.

use super::app::App;
use super::page_prompt::ALL;

impl App {
    /// The factory's lead, if it has one: the bot that answers in `#all`.
    /// forged tells clients who answers in each channel and not who leads,
    /// so a factory whose `#all` has another default bot shows that one.
    pub(super) fn lead(&self) -> Option<&str> {
        self.answers_in(ALL)
    }

    /// The bot that answers a message of yours in the open channel that
    /// names none, as forged says it.
    pub(super) fn answers_here(&self) -> Option<&str> {
        self.answers_in(&self.current)
    }

    fn answers_in(&self, channel: &str) -> Option<&str> {
        let answers = self.about.get(channel)?.default_bot.as_deref()?;
        let bot = self.bots.iter().find(|bot| bot.id == answers)?;
        Some(&bot.id)
    }

    /// The bot `word` calls after an `@`, by its id or its name.
    pub(super) fn called(&self, word: &str) -> Option<&str> {
        forge::mentions::called(word, &self.bots, self.handle.as_deref())
    }

    /// Whether `name` after an `@`, which calls no bot, is you.
    pub(super) fn is_you(&self, name: &str) -> bool {
        name == "you" || self.handle.as_deref() == Some(name)
    }

    /// The bots in the open channel, the lead after those it lists; `None`
    /// when every bot is, and under a page, from where a message goes to
    /// whoever it names.
    pub(super) fn members_here(&self) -> Option<Vec<String>> {
        if self.has_page_prompt() {
            return None;
        }
        if let Some(bot) = self.current.strip_prefix('@') {
            return Some(vec![bot.to_string()]);
        }
        let mut members = self.about.get(&self.current)?.members.clone();
        if members.is_empty() {
            return None;
        }
        let lead = self.lead().map(ToString::to_string);
        members.extend(lead.filter(|lead| !members.contains(lead)));
        Some(members)
    }
}

#[cfg(test)]
mod tests {
    use crate::tui::app::{App, Msg};
    use crate::tui::keys::tests::with_bots;
    use forge_proto::ChannelInfo;

    /// `#all` where `answers` does, and `#ops` with `members`, where
    /// developer does.
    fn app(answers: Option<&str>, members: &[&str]) -> App {
        let channel = |name: &str, members: &[&str], answers: Option<&str>| ChannelInfo {
            name: name.into(),
            members: members.iter().map(ToString::to_string).collect(),
            default_bot: answers.map(Into::into),
            instructions: None,
        };
        let mut app = with_bots();
        app.update(Msg::Channels(vec![
            channel("all", &[], answers),
            channel("ops", members, Some("developer")),
        ]));
        app
    }

    #[test]
    fn the_lead_is_in_every_channel_where_its_listed_or_last() {
        for (members, here) in [
            (&["developer"][..], ["developer", "lead"]),
            (&["lead", "developer"], ["lead", "developer"]),
        ] {
            let mut app = app(Some("lead"), members);
            assert_eq!(app.members_here(), None, "every bot is in #all");
            app.open("ops");
            assert_eq!(app.members_here(), Some(here.map(Into::into).into()));
            assert_eq!(app.lead(), Some("lead"), "wherever you are");
            assert_eq!(app.answers_here(), Some("developer"));
            app.open("@developer");
            assert_eq!(app.members_here(), Some(vec!["developer".into()]));
        }
    }

    #[test]
    fn a_factory_without_a_lead_has_none_and_nor_has_one_its_bots_dont_show() {
        for answers in [None, Some("ghost")] {
            let mut app = app(answers, &["developer"]);
            assert_eq!(app.lead(), None, "{answers:?}");
            app.open("ops");
            assert_eq!(app.members_here(), Some(vec!["developer".into()]));
        }
    }
}
