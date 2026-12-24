//! A factory's bots and the one that leads them (spec §6.1): which bot that
//! is, who is in a channel, who answers there a message that names no bot,
//! and which bot a word after `@` calls. What a message does with that is
//! `chat`'s.

use super::Bot;
use super::schema::{ChannelToml, ForgeToml};
use crate::chat::{EVERYONE, FORGE};
use crate::ids::Slug;
use std::collections::BTreeMap;

/// The id of the lead in a factory whose `forge.toml` names none.
const LEAD: &str = "lead";

/// The bots of a factory, and its lead if it has one.
#[derive(Debug, Clone, Copy)]
pub struct Team<'a> {
    pub bots: &'a BTreeMap<Slug, Bot>,
    /// In every channel, and who a message that names no bot is for.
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

    /// Whether `bot` is in `channel`: listed there, or every bot is, or it's
    /// the lead.
    pub fn is_in(self, channel: &ChannelToml, bot: &str) -> bool {
        let listed = channel.members.iter().any(|m| m.as_str() == bot);
        channel.members.is_empty() || listed || self.lead.is_some_and(|lead| lead.as_str() == bot)
    }

    /// The bot a message of yours in `channel` that names none is for: the
    /// channel's own default bot, else the lead.
    pub fn answers_in(self, channel: &'a ChannelToml) -> Option<&'a Slug> {
        channel.default_bot.as_ref().or(self.lead)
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
