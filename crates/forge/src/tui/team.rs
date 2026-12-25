//! Who is where (spec §6.1): the factory's lead, the bots in the open
//! chat, who answers a message there that names none, and which bot a name
//! calls. forged decides each of them when you send; this is what the
//! prompt, the lists and the titles say of it before.

use super::app::App;
use forge::text::clean;

impl App {
    /// The factory's lead, if it has one: the bot that answers what names
    /// no bot, in `#all` and in every project. forged says it with each
    /// project, and there's always one.
    pub(super) fn lead(&self) -> Option<&str> {
        let answers = self.projects.list.first()?.answers.as_deref()?;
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

    /// Bot `id` as it's shown: the lead by its name, every other by its id.
    pub fn shown_as(&self, id: &str) -> String {
        let bot = self.bots.iter().find(|bot| bot.id == id);
        let lead = bot.filter(|_| self.lead() == Some(id));
        clean(lead.map_or(id, |bot| &bot.name))
    }

    /// The bots where a message from here goes, the lead after those a
    /// project lists; `None` when every bot is there, as in `#all`, and on a
    /// card, which any bot can be asked on.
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
    use crate::tui::app::App;
    use crate::tui::keys::tests::with_bots;
    use crate::tui::projects::tests::{listed, shop};
    use forge_proto::ProjectInfo;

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
            assert_eq!(app.members_here(), None, "every bot is in #all");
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

    #[test]
    fn a_factory_without_a_lead_has_none_and_nor_has_one_its_bots_dont_show() {
        for answers in [None, Some("ghost")] {
            let mut app = app(answers, &["developer"]);
            assert_eq!(app.lead(), None, "{answers:?}");
            app.open("shop");
            assert_eq!(app.members_here(), Some(vec!["developer".into()]));
        }
    }
}
