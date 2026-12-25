//! Who is where (spec §6.1): the factory's lead, the bots in the open
//! chat, who answers a message there that names none, and which bot a name
//! calls. forged decides each of them when you send; this is what the
//! prompt, the lists and the titles say of it before.

use super::app::App;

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

    /// The bots in the open chat, the lead after those it lists; `None`
    /// when every bot is, as in `#all`, and under a page, from where a
    /// message goes to whoever it names.
    pub(super) fn members_here(&self) -> Option<Vec<String>> {
        if self.has_page_prompt() {
            return None;
        }
        if let Some(bot) = self.current.strip_prefix('@') {
            return Some(vec![bot.to_string()]);
        }
        let mut members = self.projects.named(&self.current)?.bots.clone();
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
    fn a_factory_without_a_lead_has_none_and_nor_has_one_its_bots_dont_show() {
        for answers in [None, Some("ghost")] {
            let mut app = app(answers, &["developer"]);
            assert_eq!(app.lead(), None, "{answers:?}");
            app.open("shop");
            assert_eq!(app.members_here(), Some(vec!["developer".into()]));
        }
    }
}
