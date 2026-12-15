//! Chat rules that don't need the daemon (spec §6).

str_enum!(
    /// Who sees a message (spec §6.2, §6.5).
    Visibility {
        /// Everyone, bots included.
        All => "all",
        /// You only, until you share it: your shell output.
        Humans => "humans",
    }
);

str_enum!(
    /// Where a piece of content came from, and so how far it's trusted
    /// (spec §16.1).
    Trust {
        /// Typed by you.
        You => "you",
        /// Committed definitions of the factory.
        Factory => "factory",
        /// Written by a bot.
        Bot => "bot",
        /// From outside: email, web, MCP results, logs, errors.
        External => "external",
    }
);

/// What every bot may write to mention you, the person (spec §6.2), so no
/// bot may have it as its id.
pub const YOU: &str = "you";

/// What you write to ask every bot in a channel at once (spec §6.2), so no
/// bot may have it as its id.
pub const EVERYONE: &str = "all";

/// The `@bot-id` mentions in a message, in order, without duplicates.
///
/// A mention starts at the beginning or after whitespace or `(`, and is made
/// of lowercase letters, digits and `-`. Trailing `-` and punctuation are not
/// part of it, so `@qa,` and `@qa.` mention `qa`. Email addresses don't count.
pub fn mentions(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let chars: Vec<char> = text.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        if c != '@' {
            continue;
        }
        let at_boundary = i == 0 || chars[i - 1].is_whitespace() || chars[i - 1] == '(';
        if !at_boundary {
            continue;
        }
        let name: String = chars[i + 1..]
            .iter()
            .take_while(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || **c == '-')
            .collect();
        let name = name.trim_end_matches('-').to_string();
        if name.chars().next().is_some_and(|c| c.is_ascii_lowercase()) && !out.contains(&name) {
            out.push(name);
        }
    }
    out
}

/// A bot's own chat is the channel `@<bot-id>`.
pub fn bot_chat(bot: &str) -> String {
    format!("@{bot}")
}

/// The bot whose chat this is, if `channel` is a bot chat.
pub fn bot_of_chat(channel: &str) -> Option<&str> {
    channel.strip_prefix('@')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_mentions() {
        assert_eq!(
            mentions("@developer fix it, then @qa."),
            ["developer", "qa"]
        );
        assert_eq!(mentions("(@qa) and @qa again"), ["qa"]);
        assert_eq!(
            mentions("mail me at onur@example.com"),
            Vec::<String>::new()
        );
        assert_eq!(mentions("@ nobody @1bad @Upper"), Vec::<String>::new());
        assert_eq!(
            mentions("@domain-expert- what's an order?"),
            ["domain-expert"]
        );
    }

    #[test]
    fn bot_chats() {
        assert_eq!(bot_chat("qa"), "@qa");
        assert_eq!(bot_of_chat("@qa"), Some("qa"));
        assert_eq!(bot_of_chat("all"), None);
    }
}
