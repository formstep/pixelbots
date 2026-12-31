//! `read_bot`, `propose_bot` and `change_bot` (spec §8.4, §10.1, ADR 51): a
//! bot reads what another is told, and proposes a new one or new
//! instructions for one there is. Each proposal waits for you as an ask, and
//! nothing is written until you say yes (`rpc/approvals/bot.rs`).
//!
//! They're only for a bot whose `bot.toml` says `bots = "ask"`, in a run your
//! own typed message started that read nothing from outside: the gate says so
//! first (`runs/agent/bots.rs`), and [`super::asking::put`] again as the
//! ask is written. Reading is open to such a run whatever it has read. A call
//! has no field for a permission: what a new bot may do is one of the shipped
//! bots', and what another may do can't be named.

use forge_core::config::BotToml;
use forge_core::new_bot::{self, MAX_INSTRUCTIONS, MAX_NEW_BOTS, NewBot, Words};
use forge_core::redact::{MARK, Redactor};
use forge_core::starter;
use serde::Deserialize;
use serde_json::{Value, json};

/// A new bot, as the bot that proposes it would have it: by itself, or in a
/// plan for a project.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BotArgs {
    pub id: String,
    pub name: String,
    pub job: String,
    pub instructions: String,
    pub like: String,
}

/// `change_bot`: all that a bot would be told. Nothing else of it can be
/// named.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RetoldArgs {
    pub bot: String,
    pub instructions: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadBotArgs {
    pub bot: String,
}

/// A call of one of the three.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BotsCall {
    Read(ReadBotArgs),
    Propose(BotProposal),
}

/// What a call proposes about a bot: a new one, or new instructions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BotProposal {
    New(BotArgs),
    Change(RetoldArgs),
}

impl BotsCall {
    /// What it acts on: the bot, as the call names it.
    pub fn target(&self) -> &str {
        match self {
            Self::Read(a) => named(&a.bot),
            Self::Propose(proposal) => proposal.target(),
        }
    }
}

impl BotProposal {
    /// The bot it's about, as the call names it.
    pub fn target(&self) -> &str {
        match self {
            Self::New(a) => named(&a.id),
            Self::Change(a) => named(&a.bot),
        }
    }
}

/// A bot's id as a call writes it, with or without the `@`.
pub fn named(id: &str) -> &str {
    let id = id.trim();
    id.strip_prefix('@').unwrap_or(id)
}

/// What a proposal of a bot without the rule is told.
pub const NO_RULE: &str = "No rule lets this bot propose or change bots. Say in your reply what \
    you'd propose. Nothing was proposed.";

/// What `read_bot` of a bot without the rule is told.
pub const NO_RULE_TO_READ: &str =
    "No rule lets this bot read what another is told. Nothing was read.";

/// What `read_bot` is told in a run that isn't your own request.
pub const NOT_ASKED_TO_READ: &str = "Only a run the person started with their own message reads \
    what a bot is told. Nothing was read.";

/// The fields of a new bot, as a call has them.
pub fn schema() -> Value {
    let like: Vec<&str> = new_bot::models().collect();
    json!({
        "type": "object",
        "properties": {
            "id": { "type": "string", "description": "Its id: lowercase letters, digits and `-`, e.g. `docs`. No bot, project or bot's name may be the same" },
            "name": { "type": "string", "description": "Its name as people read it, e.g. `Docs`" },
            "job": { "type": "string", "description": "What it does, in one line of at most 120 characters, e.g. `Writes the documentation`" },
            "instructions": { "type": "string", "description": format!("All that it's told in every run: who it is, what it does and how, at most {MAX_INSTRUCTIONS} characters. Nothing in it changes what the bot may do") },
            "like": { "type": "string", "enum": like, "description": may_do_as_much_as() }
        },
        "required": ["id", "name", "job", "instructions", "like"],
        "additionalProperties": false
    })
}

/// What each bot Forge ships may do, for the choice of one.
fn may_do_as_much_as() -> String {
    let each = new_bot::models().filter_map(|id| {
        let (toml, _) = starter::bot(id)?;
        let shipped: BotToml = toml::from_str(toml).ok()?;
        let does = new_bot::may_do(&shipped.permissions)?;
        let never = does.never.map(|never| format!("; never {never}"));
        Some(format!(
            " `{id}`: may {}; asks {}{}.",
            does.may,
            does.asks,
            never.unwrap_or_default()
        ))
    });
    let each: String = each.collect();
    format!(
        "The bot Forge ships that it may do as much as. Take the one that may do the least and \
         can still do the job.{each}"
    )
}

/// What the model is told about `new_bots` in a plan.
pub fn in_a_plan() -> Value {
    json!({
        "type": "array",
        "maxItems": MAX_NEW_BOTS,
        "description": "Bots the project needs that aren't there yet: propose one only if no bot \
                        there is can do the work. Each is also in `bots`",
        "items": schema()
    })
}

/// What the model is told about `propose_bot`.
pub fn propose_spec() -> (&'static str, Value) {
    (
        "Propose a new bot: who it is, what it does and what it's told. The person sees all of it \
         and what it may do, and nothing is made until they say yes. If it's for a new project, \
         put it in that proposal instead, as `new_bots`.",
        schema(),
    )
}

/// What the model is told about `change_bot`.
pub fn change_spec() -> (&'static str, Value) {
    (
        "Propose new instructions for a bot that's there. Read what it's told now with \
         `read_bot` first, and give all of it with your change in it. The person sees it as it is \
         and as it would be, and nothing changes until they say yes. What the bot may do, its \
         model and its skills stay.",
        json!({
            "type": "object",
            "properties": {
                "bot": { "type": "string", "description": "The bot's id" },
                "instructions": { "type": "string", "description": format!("All that it's told, not only what's new in it, at most {MAX_INSTRUCTIONS} characters") }
            },
            "required": ["bot", "instructions"],
            "additionalProperties": false
        }),
    )
}

/// What the model is told about `read_bot`.
pub fn read_spec() -> (&'static str, Value) {
    (
        "Read what a bot of the factory is told in every run, whole. It changes nothing.",
        json!({
            "type": "object",
            "properties": { "bot": { "type": "string", "description": "The bot's id" } },
            "required": ["bot"],
            "additionalProperties": false
        }),
    )
}

/// The bot `a` says, its words checked: each is shown to you whole, so none
/// may hide anything or hold a secret. Whether the factory has room for it is
/// [`crate::new_bots::joined`]'s to say. The error is why there's none.
pub fn new(a: &BotArgs, secrets: &Redactor) -> Result<NewBot, String> {
    let words = [&a.id, &a.name, &a.job, &a.instructions, &a.like];
    if words.iter().any(|word| secrets.holds_secret(word)) {
        return Err("what it says of the new bot holds what looks like a secret".into());
    }
    NewBot::new(Words {
        id: named(&a.id),
        name: &a.name,
        job: &a.job,
        instructions: &a.instructions,
        like: &a.like,
    })
}

/// All that a bot would be told, as its file would hold it.
pub fn retold(text: &str, secrets: &Redactor) -> Result<String, String> {
    let text = new_bot::instructions(text)?;
    if secrets.holds_secret(text) {
        return Err("what the bot would be told holds what looks like a secret".into());
    }
    // `read_bot` shows a mark where the file has a secret: written back, it
    // would take the place of what it hides.
    if text.contains(MARK) {
        return Err(format!(
            "it holds {MARK}, which stands for something Forge hides from you; the person can \
             change those instructions with `forge`"
        ));
    }
    Ok(format!("{text}\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn docs() -> Value {
        json!({ "id": "docs", "name": "Docs", "job": "Writes the documentation",
                "instructions": "Step by step.", "like": "developer" })
    }

    /// No call has a field for what a bot may do, so none is ever read.
    #[test]
    fn a_call_has_no_place_for_a_permission() {
        serde_json::from_value::<BotArgs>(docs()).expect("a new bot");
        for field in [
            "permissions",
            "files",
            "bots",
            "bot_toml",
            "model",
            "skills",
        ] {
            let mut more = docs();
            more[field] = json!("always");
            serde_json::from_value::<BotArgs>(more).expect_err(field);
            let mut change = json!({ "bot": "qa", "instructions": "Test." });
            change[field] = json!("always");
            serde_json::from_value::<RetoldArgs>(change).expect_err(field);
        }
    }

    #[test]
    fn no_word_of_a_new_bot_holds_a_secret() {
        let secrets = Redactor::new(["sk-hidden-value".to_string()]);
        for field in ["id", "name", "job", "instructions"] {
            let mut bot = docs();
            bot[field] = json!("sk-hidden-value");
            let bot: BotArgs = serde_json::from_value(bot).expect("its words");
            let why = new(&bot, &secrets).expect_err(field);
            assert!(why.contains("a secret"), "{field}: {why}");
            assert!(!why.contains("sk-hidden-value"), "{why}");
        }
        retold("use sk-hidden-value", &secrets).expect_err("a secret");
        let why = retold("use [redacted]", &secrets).expect_err("what's hidden");
        assert!(why.contains("hides from you"), "{why}");
        assert_eq!(retold(" Test. ", &secrets).as_deref(), Ok("Test.\n"));
    }

    /// The choice is of the bots Forge ships but its lead, each with what it
    /// may do.
    #[test]
    fn the_bots_to_be_like_are_told_with_what_they_may_do() {
        let like = &schema()["properties"]["like"];
        let ids: Vec<&str> = new_bot::models().collect();
        assert_eq!(like["enum"], json!(ids));
        let told = like["description"].as_str().expect("words");
        for id in ids {
            assert!(told.contains(&format!("`{id}`: may ")), "{id}: {told}");
        }
        assert!(!told.contains("`lead`"), "{told}");
    }
}
