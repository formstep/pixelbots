//! A factory's bots and the one that leads them (spec §6.1): which bot that
//! is, who is in a chat, and which bot a word after `@` calls. What a message
//! does with that is `chat`'s.

use super::Bot;
use super::schema::ForgeToml;
use crate::chat::{Chat, EVERYONE, FORGE, Place};
use crate::ids::Slug;
use std::collections::BTreeMap;

/// The id of the lead in a factory whose `forge.toml` names none.
pub const LEAD: &str = "lead";

/// The bots of a factory, and the one that leads them.
#[derive(Debug, Clone, Copy)]
pub struct Team<'a> {
    pub bots: &'a BTreeMap<Slug, Bot>,
    /// In every project, and who a message that names no bot is for.
    pub lead: &'a Slug,
}

/// The lead of `bots`: the one `forge` names under `[chat] default_bot`, or
/// the bot with the id `lead` where it names none. Where there's no such bot,
/// what's wrong with `forge.toml`, with the line that names one.
pub(super) fn lead(forge: &ForgeToml, bots: &BTreeMap<Slug, Bot>) -> Result<Slug, String> {
    let named = forge.chat.default_bot.as_ref();
    let id = named.map_or(LEAD, Slug::as_str);
    if let Some((id, _)) = bots.get_key_value(id) {
        return Ok(id.clone());
    }
    let name_one = match bots.keys().next() {
        Some(bot) => format!(
            "add `default_bot = \"{bot}\"`, or another of its bots, under `[chat]`, or a bot \
             `{LEAD}` in bots/{LEAD}/"
        ),
        None => format!("add a bot `{LEAD}` in bots/{LEAD}/"),
    };
    Err(match named {
        Some(bot) => format!("chat.default_bot `{bot}` isn't a bot in bots/"),
        None => format!(
            "no bot leads this factory, so nobody would answer what you write without naming \
             one: {name_one}"
        ),
    })
}

impl<'a> Team<'a> {
    /// The place `name` names, as [`Place::read`] reads it, where the lead's
    /// own chat is the lead's chat (ADR 50).
    pub fn place(self, name: &str) -> Option<Place<'_>> {
        Some(match Place::read(name)? {
            Place::Bot(bot) if bot == self.lead.as_str() => Place::Lead,
            place => place,
        })
    }

    /// The bots in `chat`, which read it: every one in the lead's, and a
    /// project's own and the lead in its. One that a project lists and the
    /// factory hasn't is none.
    pub fn members(self, chat: Chat<'_>) -> impl Iterator<Item = &'a Slug> {
        self.bots.keys().filter(move |bot| match chat {
            Chat::Lead => true,
            Chat::Project(bots) => bots.contains(bot) || self.lead == *bot,
        })
    }

    /// Whether `bot` is among the [`Team::members`] of `chat`.
    pub fn is_in(self, chat: Chat<'_>, bot: &str) -> bool {
        self.members(chat).any(|member| member.as_str() == bot)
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
                instructions_linked: false,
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

    /// `bots` led by the one with the id `lead`.
    fn led<'a>(bots: &'a BTreeMap<Slug, Bot>, lead: &'a str) -> Team<'a> {
        let (lead, _) = bots.get_key_value(lead).expect("it's one of them");
        Team { bots, lead }
    }

    #[test]
    fn the_lead_is_the_bot_forge_toml_names_or_the_one_called_lead() {
        let (both, other) = (
            bots(&[("lead", "Lead"), ("po", "PO")]),
            bots(&[("po", "PO")]),
        );
        for (chat, bots, leads) in [
            ("default_bot = \"po\"", &both, "po"),
            ("", &both, "lead"),
            ("default_bot = \"po\"", &other, "po"),
        ] {
            let lead = lead(&forge(chat), bots).expect("it has one");
            assert_eq!(lead.as_str(), leads, "{chat:?}");
        }
    }

    /// The refusal holds the line to add, with a bot that's there.
    #[test]
    fn bots_nobody_leads_are_refused_with_the_line_that_names_one() {
        let refused = |chat, ids| lead(&forge(chat), &bots(ids)).expect_err("nobody leads");
        let why = refused("", &[("qa", "QA")]);
        assert!(
            why.contains("add `default_bot = \"qa\"`, or another of its bots, under `[chat]`"),
            "{why}"
        );
        let why = refused("", &[]);
        assert!(why.ends_with("add a bot `lead` in bots/lead/"), "{why}");
        let why = refused("default_bot = \"po\"", &[("lead", "Lead")]);
        assert_eq!(why, "chat.default_bot `po` isn't a bot in bots/");
    }

    /// Yours and the lead's chat is the one everybody is in, under either
    /// name; any other bot's of before is its own.
    #[test]
    fn the_leads_own_chat_is_the_leads_chat() {
        let bots = bots(&[("lead", "Travis"), ("qa", "QA")]);
        let team = led(&bots, "qa");
        for (name, place) in [
            ("@qa", Some(Place::Lead)),
            ("all", Some(Place::Lead)),
            ("@lead", Some(Place::Bot("lead"))),
            ("@gone", Some(Place::Bot("gone"))),
            ("qa", Some(Place::Project("qa"))),
            ("#80", Some(Place::Card(80))),
            ("@", None),
        ] {
            assert_eq!(team.place(name), place, "{name}");
        }
    }

    #[test]
    fn a_projects_bots_and_the_lead_are_in_its_chat_and_every_bot_in_the_leads() {
        let bots = bots(&[("lead", "Travis"), ("ops", "Ops"), ("qa", "QA")]);
        let slug = |id| Slug::new(id).unwrap();
        // It lists one that the factory lost since.
        let listed = [slug("qa"), slug("gone")];
        let team = led(&bots, "lead");
        for (chat, members) in [
            (Chat::Lead, &["lead", "ops", "qa"][..]),
            (Chat::Project(&listed), &["lead", "qa"]),
            (Chat::Project(&[]), &["lead"]),
        ] {
            let ids: Vec<&str> = team.members(chat).map(Slug::as_str).collect();
            assert_eq!(ids, members, "{chat:?}");
            for bot in ["lead", "ops", "qa", "gone"] {
                assert_eq!(team.is_in(chat, bot), members.contains(&bot), "{bot}");
            }
        }
    }

    #[test]
    fn an_id_or_a_name_in_any_case_calls_its_bot() {
        let bots = bots(&[("lead", "Travis"), ("qa", "QA"), ("domain-expert", "Dom-1")]);
        let team = led(&bots, "lead");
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
        let team = led(&bots, "a");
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
