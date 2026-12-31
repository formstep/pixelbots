//! A bot that a bot proposes (ADR 51): its words, checked, and the `bot.toml`
//! that Forge makes of them.
//!
//! The bot that proposes it says who it is and what it's told, and names one
//! of the bots Forge ships. What it may do is that one's `[permissions]`, as
//! Forge ships them: no word of the proposal is ever read as a rule. What you
//! say yes to is a [`NewBot`], which holds both files as they'd be written.

mod may;

pub use may::{MayDo, may_do};

use crate::chat::{EVERYONE, FORGE, YOU};
use crate::config::{Bot, BotToml, Factory, LEAD, PermissionsSection};
use crate::ids::Slug;
use crate::starter;
use crate::text::{Lines, in_a_line, unseen};
use serde::{Deserialize, Serialize};

/// The most new bots in one plan: you read each of them before your yes.
pub const MAX_NEW_BOTS: usize = 5;
/// The longest name of a bot, in characters.
pub const MAX_NAME: usize = 40;
/// The longest job of a bot, in characters.
pub const MAX_JOB: usize = 120;
/// The most characters of what a bot is told.
pub const MAX_INSTRUCTIONS: usize = 20_000;

/// A new bot as a bot proposes it, unchecked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Words<'a> {
    pub id: &'a str,
    pub name: &'a str,
    /// What it does, in a line: its `description`.
    pub job: &'a str,
    pub instructions: &'a str,
    /// The bot Forge ships that it may do as much as.
    pub like: &'a str,
}

/// A new bot, checked, as you're asked about it and as it's written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewBot {
    pub id: Slug,
    pub name: String,
    pub job: String,
    /// What it's told, whole: its `system.md`.
    pub instructions: String,
    /// The bot Forge ships whose permissions it has.
    pub like: Slug,
    /// Its `bot.toml`, made by Forge.
    pub bot_toml: String,
}

impl NewBot {
    /// The bot `words` say, or why there can't be one. Whether the factory
    /// has room for it is [`Self::fits`]'s to say.
    pub fn new(words: Words<'_>) -> Result<Self, String> {
        let id = Slug::new(words.id.trim()).map_err(|e| e.to_string())?;
        let name = name(words.name)?;
        let job = line("its job", words.job, MAX_JOB)?;
        let instructions = instructions(words.instructions)?;
        let like = like(words.like)?;
        let bot_toml = bot_toml(&id, name, job, &like)?;
        Ok(Self {
            name: name.into(),
            job: job.into(),
            instructions: instructions.into(),
            id,
            like,
            bot_toml,
        })
    }

    /// Whether this Forge would still make the same files of its words: one
    /// that ships other permissions since doesn't.
    pub fn is_as_made(&self) -> bool {
        let again = Self::new(Words {
            id: self.id.as_str(),
            name: &self.name,
            job: &self.job,
            instructions: &self.instructions,
            like: self.like.as_str(),
        });
        again.as_ref() == Ok(self)
    }

    /// Its folder, from the factory folder.
    pub fn dir(&self) -> String {
        format!("bots/{}", self.id)
    }

    /// Its two files, by their names in [`Self::dir`], with all they hold.
    pub fn files(&self) -> [(&'static str, String); 2] {
        [
            ("bot.toml", self.bot_toml.clone()),
            ("system.md", format!("{}\n", self.instructions)),
        ]
    }

    /// The bot as a factory with its files in it has it.
    pub fn loaded(&self) -> Result<Bot, String> {
        let [(_, toml), (_, system_prompt)] = self.files();
        Ok(Bot {
            config: toml::from_str(&toml).map_err(|e| e.to_string())?,
            system_prompt,
            instructions_linked: false,
            skills: Vec::new(),
            template: None,
        })
    }

    /// What it may do, read from its `bot.toml` as it would be written.
    pub fn may_do(&self) -> Result<MayDo, String> {
        let read = self.loaded()?.config;
        told_of(&self.like, &read.permissions)
    }

    /// Whether `factory` has nobody it could be taken for: no word that calls
    /// it calls another bot, you (`is_you`) or Forge, in upper or lower case.
    pub fn fits(&self, factory: &Factory, is_you: impl Fn(&str) -> bool) -> Result<(), String> {
        for word in self.called() {
            if [EVERYONE, FORGE, YOU].contains(&word.as_str()) || is_you(&word) {
                return Err(format!(
                    "a bot can't be called `{word}`: that name has a meaning of its own"
                ));
            }
            let taken = factory.bots.iter().find(|(id, bot)| {
                id.as_str() == word || bot.config.bot.name.to_lowercase() == word
            });
            if let Some((id, _)) = taken {
                return Err(format!("there's a bot called `{id}` already"));
            }
        }
        Ok(())
    }

    /// Whether a word that calls it calls `other` too.
    pub fn is_called_as(&self, other: &Self) -> bool {
        let theirs = other.called();
        self.called().iter().any(|word| theirs.contains(word))
    }

    /// What calls it, in lower case: its id and its name.
    pub fn called(&self) -> [String; 2] {
        [self.id.to_string(), self.name.to_lowercase()]
    }
}

/// `text` as what a bot is told: trimmed, some, and nothing in it that you
/// wouldn't see.
pub fn instructions(text: &str) -> Result<&str, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("say what the bot is told".into());
    }
    if text.chars().count() > MAX_INSTRUCTIONS {
        return Err(format!(
            "what a bot is told takes at most {MAX_INSTRUCTIONS} characters"
        ));
    }
    match unseen(text, Lines::Many) {
        Some(c) => Err(format!(
            "what a bot is told is plain text, and U+{:04X} in it isn't shown",
            u32::from(c)
        )),
        None => Ok(text),
    }
}

/// A name is words of letters and digits: nothing in it reads as the next
/// part of the line it stands in.
fn name(text: &str) -> Result<&str, String> {
    let name = line("its name", text, MAX_NAME)?;
    if name
        .chars()
        .all(|c| c.is_alphanumeric() || c == ' ' || c == '-')
    {
        Ok(name)
    } else {
        Err("a bot's name is letters, digits, spaces and `-`".into())
    }
}

/// `text` as `what`, a line of at most `most` characters that you see all of.
fn line<'t>(what: &str, text: &'t str, most: usize) -> Result<&'t str, String> {
    let text = text.trim();
    let fits = !text.is_empty() && text.chars().count() <= most && in_a_line(text) == text;
    fits.then_some(text)
        .ok_or_else(|| format!("{what} is one plain line of at most {most} characters"))
}

/// The bots Forge ships that a new one may do as much as: each but the lead,
/// whose rules are the lead's alone.
pub fn models() -> impl Iterator<Item = &'static str> {
    starter::BOTS.iter().copied().filter(|id| *id != LEAD)
}

fn like(id: &str) -> Result<Slug, String> {
    let id = id.trim();
    if id == LEAD {
        return Err(format!(
            "no bot may do as much as `{LEAD}`: name another of the bots Forge ships"
        ));
    }
    if models().any(|model| model == id) {
        return Slug::new(id).map_err(|e| e.to_string());
    }
    let ships: Vec<&str> = models().collect();
    Err(format!(
        "Forge ships no such bot to do as much as; it ships {}",
        ships.join(", ")
    ))
}

/// The `bot.toml` of a bot with the permissions of the shipped `like`, which
/// are its text as it's shipped. It's read back before anyone sees it: it
/// says what it was made of, and nothing more than `like`'s.
fn bot_toml(id: &Slug, name: &str, job: &str, like: &Slug) -> Result<String, String> {
    const RULES: &str = "[permissions]\n";
    let unreadable = || format!("Forge can't read the permissions of its own bot `{like}`");
    let (shipped, _) = starter::bot(like.as_str()).ok_or_else(unreadable)?;
    let rules = shipped.find(RULES).ok_or_else(unreadable)?;
    let text = |value: &str| toml::Value::from(value).to_string();
    let made = format!(
        "[bot]\nid = {}\nname = {}\ndescription = {}\n\n{}",
        text(id.as_str()),
        text(name),
        text(job),
        &shipped[rules..]
    );
    let shipped: BotToml = toml::from_str(shipped).map_err(|_unread| unreadable())?;
    let read: BotToml = toml::from_str(&made).map_err(|e| e.to_string())?;
    let said = (&read.bot.id, read.bot.name.as_str(), &*read.bot.description);
    let rest = |bot: &BotToml| {
        let BotToml {
            model,
            context,
            permissions,
            budgets,
            ..
        } = bot.clone();
        (model, context, permissions, budgets)
    };
    if said != (id, name, job) || rest(&read) != rest(&shipped) {
        return Err("its words can't be written in a bot.toml".into());
    }
    told_of(like, &read.permissions)?;
    Ok(made)
}

fn told_of(like: &Slug, rules: &PermissionsSection) -> Result<MayDo, String> {
    may_do(rules).ok_or_else(|| {
        format!("`{like}` may do something Forge has no plain words for, so no bot can be like it")
    })
}

#[cfg(test)]
mod tests;
