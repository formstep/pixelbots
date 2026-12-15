//! The board (spec §10.1): cards in five columns, each with the one
//! responsible for it, comments and an activity trail. A card a bot is
//! responsible for starts that bot when it moves to Ready.

use crate::Slug;

str_enum!(
    /// A board's columns, left to right.
    Column {
        Backlog => "backlog",
        Ready => "ready",
        InProgress => "in_progress",
        Review => "review",
        Done => "done",
    }
);

impl Column {
    /// As the board shows it: `in progress`.
    pub fn title(self) -> &'static str {
        match self {
            Self::Backlog => "backlog",
            Self::Ready => "ready",
            Self::InProgress => "in progress",
            Self::Review => "review",
            Self::Done => "done",
        }
    }
}

str_enum!(
    /// How soon a card matters.
    Priority {
        Low => "low",
        Normal => "normal",
        High => "high",
        Urgent => "urgent",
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

/// Who did something on the board, or is responsible for a card.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Who {
    You,
    Bot(Slug),
}

impl Who {
    /// As stored: `you` or `bot:<id>`.
    pub fn to_text(&self) -> String {
        match self {
            Self::You => "you".into(),
            Self::Bot(id) => format!("bot:{}", id.as_str()),
        }
    }

    /// Read what [`Who::to_text`] wrote.
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "you" => Some(Self::You),
            _ => Slug::new(text.strip_prefix("bot:")?).ok().map(Self::Bot),
        }
    }

    /// As the board shows it: `you` or the bot's id.
    pub fn name(&self) -> &str {
        match self {
            Self::You => "you",
            Self::Bot(id) => id.as_str(),
        }
    }

    /// How far what it writes is trusted.
    pub fn trust(&self) -> Trust {
        match self {
            Self::You => Trust::You,
            Self::Bot(_) => Trust::Bot,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_reads_back_as_written() {
        let bot = Who::Bot(Slug::new("developer").unwrap());
        for who in [Who::You, bot] {
            assert_eq!(Who::parse(&who.to_text()), Some(who));
        }
        for not in ["", "You", "developer", "bot:", "bot:Dev", "bot:you!"] {
            assert_eq!(Who::parse(not), None, "{not}");
        }
    }
}
