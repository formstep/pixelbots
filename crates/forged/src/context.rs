//! What a bot sees (spec §5.2): its instructions, then the channel's recent
//! conversation. A run starts from these seed messages and adds its own
//! turns and tool results. Skills, knowledge and memories join in M2.

use forge_core::config::{Bot, Factory};
use forge_llm::{ChatMessage, ChatRequest, ToolSpec};
use forge_store::messages::Message;
use std::fmt::Write as _;

/// How many recent messages of the channel a turn includes.
pub const HISTORY_LIMIT: u32 = 30;

/// The provider name for a bot: its own setting, else the factory default.
pub fn provider_name<'f>(factory: &'f Factory, bot: &'f Bot) -> &'f str {
    bot.config
        .model
        .provider
        .as_deref()
        .unwrap_or(&factory.forge.defaults.provider)
}

/// The messages a run of `bot` in a channel starts from. `project` is the
/// project the run works in, if any.
pub fn seed(
    factory: &Factory,
    bot: &Bot,
    history: &[Message],
    project: Option<&str>,
) -> Vec<ChatMessage> {
    let id = bot.config.bot.id.as_str();
    let mut messages = vec![ChatMessage::system(system_prompt(factory, bot, project))];
    messages.extend(
        history
            .iter()
            .filter(|m| m.author_kind != "forge")
            .map(|m| {
                if m.author == id {
                    ChatMessage::assistant(&m.text)
                } else if m.author_kind == "shell" {
                    ChatMessage::user(format!("{} (shell):\n{}", m.author, m.text))
                } else {
                    ChatMessage::user(format!("{}: {}", m.author, m.text))
                }
            }),
    );
    messages
}

/// The request for the next model turn of a run.
pub fn request(
    factory: &Factory,
    bot: &Bot,
    messages: Vec<ChatMessage>,
    tools: Vec<ToolSpec>,
) -> ChatRequest {
    let model = &bot.config.model;
    let defaults = &factory.forge.defaults;
    ChatRequest {
        model: model
            .model
            .clone()
            .unwrap_or_else(|| defaults.model.clone()),
        messages,
        tools,
        temperature: Some(model.temperature.unwrap_or(defaults.temperature)),
        max_output_tokens: None,
    }
}

fn system_prompt(factory: &Factory, bot: &Bot, project: Option<&str>) -> String {
    let b = &bot.config.bot;
    let mut prompt = format!(
        "You are {}, a bot in the Forge factory \"{}\".",
        b.name, factory.forge.factory.name
    );
    if !b.description.is_empty() {
        prompt.push(' ');
        prompt.push_str(&b.description);
        if !b.description.ends_with('.') {
            prompt.push('.');
        }
    }
    prompt.push_str("\nMessages from other participants start with their name, e.g. `you: ...`.\n");
    if let Some(project) = project {
        let _ = writeln!(
            prompt,
            "You work in the folder of the project `{project}`. Use the tools to look at and \
             change its files; paths are relative to that folder."
        );
    }
    prompt.push('\n');
    prompt.push_str(&bot.system_prompt);
    prompt
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_llm::Role;

    fn message(author: &str, kind: &str, text: &str) -> Message {
        Message {
            seq: 1,
            id: "m".into(),
            channel: "all".into(),
            author: author.into(),
            author_kind: kind.into(),
            trust: "you".into(),
            text: text.into(),
            run_id: None,
            ts_ms: 0,
            visibility: forge_core::chat::Visibility::All,
        }
    }

    #[test]
    fn the_bot_sees_its_own_replies_as_its_own_and_skips_forge_notices() {
        let dir = forge_testkit::temp_factory();
        let factory = forge_core::config::load_factory(dir.path()).unwrap();
        let bot = &factory.bots["developer"];
        let history = [
            message("you", "you", "fix the build"),
            message("developer", "bot", "on it"),
            message("forge", "forge", "run #1 was interrupted"),
        ];
        let req = request(
            &factory,
            bot,
            seed(&factory, bot, &history, None),
            Vec::new(),
        );
        let roles: Vec<Role> = req.messages.iter().map(|m| m.role).collect();
        assert_eq!(roles, [Role::System, Role::User, Role::Assistant]);
        assert_eq!(req.messages[1].content, "you: fix the build");
        assert!(
            req.messages[0]
                .content
                .starts_with("You are Developer, a bot")
        );
        assert!(req.messages[0].content.ends_with("Write and fix code."));
        assert_eq!(req.model, "fake");
        assert_eq!(provider_name(&factory, bot), "fake");
        assert!(!req.messages[0].content.contains("project"));

        let seeded = seed(&factory, bot, &history, Some("shop"));
        assert!(
            seeded[0]
                .content
                .contains("You work in the folder of the project `shop`.")
        );
    }
}
