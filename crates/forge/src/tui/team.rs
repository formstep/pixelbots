//! Who is where (spec §6.1): the factory's lead, the bots in the open
//! chat, who answers a message there that names none, and which bot a name
//! calls. forged decides each of them when you send; this is what the
//! prompt, the lists and the titles say of it before.

use super::app::{App, Effect, Request};
use forge::text::{LEADS_CHAT, clean};
use forge_proto::LEAD_CHAT;

impl App {
    /// The factory's lead, once forged has listed the projects and the bots:
    /// the bot that answers what names no bot, in its own chat and in every
    /// project. forged says it with each project, and there's always one.
    pub(super) fn lead(&self) -> Option<&str> {
        let answers = self.projects.list.first()?.answers.as_deref()?;
        let bot = self.bots.iter().find(|bot| bot.id == answers)?;
        Some(&bot.id)
    }

    /// What the lead's chat is called: `Travis's chat`.
    pub fn leads_chat(&self) -> String {
        match self.lead() {
            Some(lead) => format!("{}'s chat", self.shown_as(lead)),
            None => LEADS_CHAT.into(),
        }
    }

    /// The projects or the bots were listed. If another bot leads now, what
    /// was said to it alone stands in the lead's chat: that's read again, and
    /// opened if the bot's own was open.
    pub(super) fn lead_known(&mut self) -> Vec<Effect> {
        let Some(lead) = self.lead().map(String::from) else {
            return Vec::new();
        };
        let mut effects = Vec::new();
        if self.current.strip_prefix('@') == Some(&lead) {
            effects.extend(self.open(LEAD_CHAT));
        }
        let was = self.led_by.replace(lead);
        if was.is_some_and(|was| Some(&was) != self.led_by.as_ref()) {
            effects.push(Effect::Request(Request::LoadHistory(LEAD_CHAT.into())));
        }
        effects
    }

    /// The bot `word` calls after an `@`, by its id or its name.
    pub(super) fn called(&self, word: &str) -> Option<&str> {
        forge::mentions::called(word, &self.bots, self.handle.as_deref())
    }

    /// Whether `name` after an `@`, which calls no bot, is you.
    pub(super) fn is_you(&self, name: &str) -> bool {
        name == "you" || self.handle.as_deref() == Some(name)
    }

    /// Bot `id` as it's shown: the lead by its name, every other by its id.
    pub fn shown_as(&self, id: &str) -> String {
        let bot = self.bots.iter().find(|bot| bot.id == id);
        let lead = bot.filter(|_| self.lead() == Some(id));
        clean(lead.map_or(id, |bot| &bot.name))
    }

    /// The bots where a message from here goes, the lead after those a
    /// project lists; `None` when every bot is there, as in the lead's chat,
    /// and on a card, which any bot can be asked on.
    pub(super) fn members_here(&self) -> Option<Vec<String>> {
        if let Some(about) = self.page_about() {
            return self.members_of(&self.page_place(about));
        }
        if let Some(bot) = self.current.strip_prefix('@') {
            return Some(vec![bot.to_string()]);
        }
        self.members_of(&self.current)
    }

    /// The bots in project `name`, the lead after those it lists; `None`
    /// where that's no project.
    pub(super) fn members_of(&self, name: &str) -> Option<Vec<String>> {
        let mut members = self.projects.named(name)?.bots.clone();
        let lead = self.lead().map(ToString::to_string);
        members.extend(lead.filter(|lead| !members.contains(lead)));
        Some(members)
    }
}

#[cfg(test)]
mod tests {
    use crate::tui::app::{App, Effect, Request};
    use crate::tui::keys::tests::with_bots;
    use crate::tui::projects::tests::{listed, shop};
    use forge_proto::{LEAD_CHAT, ProjectInfo};

    /// The project `shop` with `bots`, where `answers` does.
    fn app(answers: Option<&str>, bots: &[&str]) -> App {
        let mut app = with_bots();
        app.update(listed(vec![ProjectInfo {
            answers: answers.map(Into::into),
            ..shop(bots)
        }]));
        app
    }

    #[test]
    fn the_lead_is_in_every_project_where_its_listed_or_last() {
        for (bots, here) in [
            (&["developer"][..], &["developer", "lead"][..]),
            (&["lead", "developer"], &["lead", "developer"]),
            (&[], &["lead"]),
        ] {
            let mut app = app(Some("lead"), bots);
            assert_eq!(app.members_here(), None, "every bot is in the lead's");
            app.open("shop");
            let here = here.iter().map(ToString::to_string).collect();
            assert_eq!(app.members_here(), Some(here));
            assert_eq!(app.lead(), Some("lead"), "wherever you are");
            app.open("@developer");
            assert_eq!(app.members_here(), Some(vec!["developer".into()]));
        }
    }

    #[test]
    fn the_lead_is_shown_by_its_name_and_every_other_bot_by_its_id() {
        let mut app = app(Some("lead"), &["developer"]);
        app.bots[0].name = "Travis\u{1b}[2J".into();
        app.bots[1].name = "Dee".into();
        let shown = ["lead", "developer", "ghost"].map(|id| app.shown_as(id));
        assert_eq!(shown, ["Travis", "developer", "ghost"]);
    }

    /// The lead's own chat is the first one, by its name.
    #[test]
    fn the_leads_chat_is_one_place_by_either_name() {
        let mut app = app(Some("lead"), &["developer"]);
        app.bots[0].name = "Travis".into();
        assert_eq!(app.leads_chat(), "Travis's chat");
        app.open("shop");
        app.open("@lead");
        assert_eq!((app.current.as_str(), app.picked()), (LEAD_CHAT, LEAD_CHAT));
    }

    /// The chat of a bot that leads from now on is the lead's chat, which
    /// has what was said there.
    #[test]
    fn another_leads_chat_is_the_first_once_it_leads() {
        let mut app = app(Some("lead"), &["developer"]);
        app.open("@developer");
        let led_by = |bot: &str| {
            listed(vec![ProjectInfo {
                answers: Some(bot.into()),
                ..shop(&["developer"])
            }])
        };
        let read = Effect::Request(Request::LoadHistory(LEAD_CHAT.into()));
        assert!(!app.update(led_by("lead")).contains(&read), "as it was");
        assert_eq!(app.current, "@developer");
        assert!(app.update(led_by("developer")).contains(&read));
        assert_eq!(app.current, LEAD_CHAT);
        assert_eq!(app.leads_chat(), "developer's chat");
    }

    #[test]
    fn who_leads_isnt_known_until_the_projects_and_the_bots_say() {
        for answers in [None, Some("ghost")] {
            let mut app = app(answers, &["developer"]);
            assert_eq!(app.lead(), None, "{answers:?}");
            assert_eq!(app.leads_chat(), "the lead's chat");
            app.open("shop");
            assert_eq!(app.members_here(), Some(vec!["developer".into()]));
        }
    }
}
