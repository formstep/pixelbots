//! Who is where (spec §6.1): the factory's lead, the bots in the open
//! chat, who answers a message there that names none, and which bot a name
//! calls. forged decides each of them when you send; this is what the
//! prompt, the lists and the titles say of it before.

use super::app::{App, Effect, Request};
use forge_proto::{BotInfo, LEAD_CHAT};

impl App {
    /// The factory's lead, once forged has listed the projects and the bots:
    /// the bot that answers what names no bot, in its own chat and in every
    /// project. forged says it with each project, and there's always one.
    pub(super) fn lead(&self) -> Option<&str> {
        let answers = self.projects.list.first()?.answers.as_deref()?;
        let bot = self.bots.iter().find(|bot| bot.id == answers)?;
        Some(&bot.id)
    }

    pub(super) fn bots_loaded(&mut self, bots: Vec<BotInfo>) -> Vec<Effect> {
        let places = self.places();
        self.bots = bots;
        let mut effects = self.leave_place_gone(&places);
        effects.extend(self.lead_known());
        effects
    }

    /// The projects or the bots were listed. If another bot leads now, what
    /// was said to it alone stands in the factory's chat: that's read again.
    pub(super) fn lead_known(&mut self) -> Option<Effect> {
        let lead = self.lead()?.to_string();
        let was = self.led_by.replace(lead);
        let another = was.is_some_and(|was| Some(&was) != self.led_by.as_ref());
        another.then(|| Effect::Request(Request::LoadHistory(LEAD_CHAT.into())))
    }

    /// The bot `word` calls after an `@`, by its id or its name.
    pub(super) fn called(&self, word: &str) -> Option<&str> {
        forge::mentions::called(word, &self.bots, self.handle.as_deref())
    }

    /// Whether `name` after an `@`, which calls no bot, is you.
    pub(super) fn is_you(&self, name: &str) -> bool {
        name == "you" || self.handle.as_deref() == Some(name)
    }

    /// The bots where a message from here goes, the lead after those a
    /// project lists; `None` when every bot is there, as in the factory's
    /// chat, and on a card, which any bot can be asked on.
    pub(super) fn members_here(&self) -> Option<Vec<String>> {
        match self.page_about() {
            Some(about) => self.members_of(&self.page_place(about)),
            None => self.members_of(&self.current),
        }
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
    use crate::tui::places::View;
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
            app.go_to_bot("developer", View::Work);
            assert_eq!(app.members_here(), None, "it's written to there");
        }
    }

    /// What was said to a bot alone before it led is in the factory's chat
    /// from now on.
    #[test]
    fn another_lead_has_the_factorys_chat_read_again() {
        let mut app = app(Some("lead"), &["developer"]);
        let led_by = |bot: &str| {
            listed(vec![ProjectInfo {
                answers: Some(bot.into()),
                ..shop(&["developer"])
            }])
        };
        let read = Effect::Request(Request::LoadHistory(LEAD_CHAT.into()));
        assert!(!app.update(led_by("lead")).contains(&read), "as it was");
        assert!(app.update(led_by("developer")).contains(&read));
    }

    #[test]
    fn who_leads_isnt_known_until_the_projects_and_the_bots_say() {
        for answers in [None, Some("ghost")] {
            let mut app = app(answers, &["developer"]);
            assert_eq!(app.lead(), None, "{answers:?}");
            app.open("shop");
            assert_eq!(app.members_here(), Some(vec!["developer".into()]));
        }
    }
}
