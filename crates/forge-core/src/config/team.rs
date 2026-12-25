//! A factory's bots and the one that leads them (spec §6.1): which bot that
//! is, who is in a chat, who answers there a message that names no bot, and
//! which bot a word after `@` calls. What a message does with that is
//! `chat`'s.

use super::Bot;
use super::schema::ForgeToml;
use crate::chat::{Chat, EVERYONE, FORGE};
use crate::ids::Slug;
use std::collections::BTreeMap;

/// The id of the lead in a factory whose `forge.toml` names none.
const LEAD: &str = "lead";

/// The bots of a factory, and its lead if it has one.
#[derive(Debug, Clone, Copy)]
pub struct Team<'a> {
    pub bots: &'a BTreeMap<Slug, Bot>,
    /// In every project, and who a message that names no bot is for.
    pub lead: Option<&'a Slug>,
}

impl<'a> Team<'a> {
    /// `bots` with the lead `forge` names under `[chat] default_bot`, or
    /// the bot with the id `lead` where it names none.
    pub(super) fn of(forge: Option<&ForgeToml>, bots: &'a BTreeMap<Slug, Bot>) -> Self {
        let named = forge.and_then(|f| f.chat.default_bot.as_ref());
        let lead = bots.get_key_value(named.map_or(LEAD, Slug::as_str));
        Self {
            bots,
            lead: lead.map(|(id, _)| id),
        }
    }

    /// The bots in `chat`, which read it: every one in `#all`, a project's
    /// own and the lead in its, and a bot's page its bot. One that a project
    /// lists and the factory hasn't is none.
    pub fn members(self, chat: Chat<'_>) -> impl Iterator<Item = &'a Slug> {
        self.bots.keys().filter(move |bot| match chat {
            Chat::All => true,
            Chat::Project(bots) => bots.contains(bot) || self.lead == Some(*bot),
            Chat::Bot(own) => own == bot.as_str(),
        })
    }

    /// Whether `bot` is among the [`Team::members`] of `chat`.
    pub fn is_in(self, chat: Chat<'_>, bot: &str) -> bool {
        self.members(chat).any(|member| member.as_str() == bot)
    }

    /// The bot a message of yours in `chat` that names none is for: the lead,
    /// and on a bot's page its bot.
    pub fn answers_in(self, chat: Chat<'_>) -> Option<&'a Slug> {
        match chat {
            Chat::All | Chat::Project(_) => self.lead,
            Chat::Bot(own) => self.bots.get_key_value(own).map(|(id, _)| id),
        }
    }

    /// The bot `word` calls, as written after an `@`: the one with that id,
    /// or the one with that name in upper or lower case. A name calls nobody
    /// if two bots have it, or if it's another bot's id or a word that has
    /// a meaning of its own: `you`, your handle (`is_you`), `all`, `forge`.
    pub fn called(self, word: &str, is_you: impl Fn(&str) -> bool) -> Option<&'a Slug> {
        if let Some((id, _)) = self.bots.get_key_value(word) {
            return Some(id);
        }
        let name = word.to_ascii_lowercase();
        if [EVERYONE, FORGE].contains(&name.as_str()) || is_you(&name) {
            return None;
        }
        let mut named = self
            .bots
            .iter()
            .filter(|(_, bot)| bot.config.bot.name.eq_ignore_ascii_case(&name))
            .map(|(id, _)| id);
        let (id, another) = (named.next()?, named.next());
        let anothers_id = id.as_str() != name && self.bots.contains_key(name.as_str());
        (another.is_none() && !anothers_id).then_some(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::BotToml;

    /// Bots by id and name.
    fn bots(named: &[(&str, &str)]) -> BTreeMap<Slug, Bot> {
        let bot = |(id, name): &(&str, &str)| {
            let toml = format!("[bot]\nid = \"{id}\"\nname = \"{name}\"\n");
            let config: BotToml = toml::from_str(&toml).unwrap();
            let bot = Bot {
                config,
                system_prompt: String::new(),
                skills: Vec::new(),
                template: None,
            };
            (Slug::new(*id).unwrap(), bot)
        };
        named.iter().map(bot).collect()
    }

    fn forge(chat: &str) -> ForgeToml {
        let toml = format!(
            "[factory]\nid = \"acme\"\nname = \"ACME\"\nschema_version = 3\n\n[chat]\n{chat}\n"
        );
        toml::from_str(&toml).unwrap()
    }

    #[test]
    fn the_lead_is_the_bot_forge_toml_names_or_the_one_called_lead() {
        let (both, other) = (
            bots(&[("lead", "Lead"), ("po", "PO")]),
            bots(&[("po", "PO")]),
        );
        for (chat, bots, leads) in [
            ("default_bot = \"po\"", &both, Some("po")),
            ("", &both, Some("lead")),
            ("default_bot = \"po\"", &other, Some("po")),
            ("", &other, None),
        ] {
            let forge = forge(chat);
            let team = Team::of(Some(&forge), bots);
            assert_eq!(team.lead.map(Slug::as_str), leads, "{chat:?}");
        }
    }

    /// Who is in each chat, and who answers there what names no bot.
    #[test]
    fn a_projects_bots_and_the_lead_are_in_it_and_the_lead_answers() {
        let bots = bots(&[("lead", "Travis"), ("ops", "Ops"), ("qa", "QA")]);
        let slug = |id| Slug::new(id).unwrap();
        // It lists one that the factory lost since.
        let listed = [slug("qa"), slug("gone")];
        let team = Team::of(None, &bots);
        for (chat, members, answers) in [
            (Chat::All, &["lead", "ops", "qa"][..], Some("lead")),
            (Chat::Project(&listed), &["lead", "qa"], Some("lead")),
            (Chat::Project(&[]), &["lead"], Some("lead")),
            (Chat::Bot("qa"), &["qa"], Some("qa")),
            (Chat::Bot("gone"), &[], None),
        ] {
            let ids: Vec<&str> = team.members(chat).map(Slug::as_str).collect();
            assert_eq!(ids, members, "{chat:?}");
            assert_eq!(team.answers_in(chat).map(Slug::as_str), answers, "{chat:?}");
            for bot in ["lead", "ops", "qa", "gone"] {
                assert_eq!(team.is_in(chat, bot), members.contains(&bot), "{bot}");
            }
        }
        let leaderless = Team { lead: None, ..team };
        assert_eq!(leaderless.answers_in(Chat::Project(&listed)), None);
        assert_eq!(leaderless.members(Chat::Project(&listed)).count(), 1);
    }

    #[test]
    fn an_id_or_a_name_in_any_case_calls_its_bot() {
        let bots = bots(&[("lead", "Travis"), ("qa", "QA"), ("domain-expert", "Dom-1")]);
        let team = Team::of(None, &bots);
        for (word, id) in [
            ("lead", "lead"),
            ("travis", "lead"),
            ("Travis", "lead"),
            ("TRAVIS", "lead"),
            ("qa", "qa"),
            // Its name is its own id in capitals.
            ("QA", "qa"),
            ("dom-1", "domain-expert"),
        ] {
            let called = team.called(word, |_| false);
            assert_eq!(called.map(Slug::as_str), Some(id), "{word}");
        }
    }

    #[test]
    fn a_name_that_could_be_another_calls_nobody() {
        let bots = bots(&[
            ("a", "Twin"),
            ("b", "twin"),
            // Named as another bot's id.
            ("c", "Travis"),
            ("travis", "Someone"),
            // Two bots' name, and the id of one of them.
            ("dev", "Dev"),
            ("dev-two", "Dev"),
            ("d", "You"),
            ("e", "All"),
            ("f", "Forge"),
            ("g", "Onur"),
            ("h", "Domain expert"),
        ]);
        let team = Team::of(None, &bots);
        let is_you = |name: &str| name == "you" || name == "onur";
        for word in [
            "twin", "Twin", "Travis", "Dev", "you", "You", "all", "All", "ALL", "forge", "Forge",
            "onur", "Onur", "domain", "Domain", "nobody", "",
        ] {
            assert_eq!(team.called(word, is_you), None, "{word:?}");
        }
        let id = |word| team.called(word, is_you).map(Slug::as_str);
        assert_eq!(id("travis"), Some("travis"), "an id comes before a name");
        assert_eq!(id("dev"), Some("dev"));
        assert_eq!(id("someone"), Some("travis"));
    }
}
