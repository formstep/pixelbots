//! What you are writing at the bottom of a chat (spec §6): a draft, a
//! message whose runs you are confirming, the command of an ask you are
//! editing, or why you say no to one. One value, so what keys and Enter do is
//! read from one place.

mod writing;

use super::page_prompt::About;
use super::saying_no::NoTo;
use super::to_card::Plan;
use forge_proto::ALL;
use forge_text::{code, mention_spans as mentions};
use std::ops::Range;
pub use writing::{Breaks, Edit, Step, Writing};

/// A message of yours and where it goes. It's made once, when you press
/// Enter: what's previewed is what you confirm, and what's posted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outgoing {
    /// `all`, a project, or a card (`#80`).
    pub channel: String,
    /// What you wrote.
    pub text: String,
    /// The page you wrote it under and what's picked there; none in the
    /// chat.
    pub about: Option<About>,
    /// The bot that page writes to. It's named before your words, unless
    /// those name somebody.
    pub bot: Option<String>,
}

impl Outgoing {
    /// A message to the chat that's open.
    pub fn in_chat(channel: &str, text: &str) -> Self {
        Self {
            channel: channel.into(),
            text: text.into(),
            about: None,
            bot: None,
        }
    }

    /// The key its draft is kept by: where it goes, and whom it's for if
    /// that isn't who answers there.
    pub fn draft(&self) -> String {
        draft_for(&self.channel, self.bot.as_deref())
    }

    /// The card the page it's from names in it, and not you: the one
    /// picked on a project's page. One written on a card's own page is on
    /// the card, and names none.
    pub fn page_card(&self) -> Option<u64> {
        match self.about? {
            About::Project(card) => card,
            // A file's number and a run's aren't a card's.
            About::ProjectFile(_)
            | About::Runs(_)
            | About::Card(_)
            | About::Waiting(_)
            | About::Bot
            | About::Knowledge
            | About::Factory
            | About::Log
            | About::Settings => None,
        }
    }

    /// Whether it asks `bot` by `@all` alone, for a roll call
    /// (spec §6.2): a bot it also names gets an ordinary run. The preview
    /// doesn't say which a run would be, so this reads the message by the
    /// rule forged does. `called` says which bot a name calls.
    pub fn only_calls_the_roll_of<'a>(
        &self,
        bot: &str,
        called: impl Fn(&str) -> Option<&'a str>,
    ) -> bool {
        let mentioned = mentions(&self.text);
        let all = mentioned.iter().any(|(_, name)| *name == ALL);
        let named = mentioned
            .iter()
            .any(|(_, name)| *name == bot || called(name) == Some(bot));
        all && !named
    }

    /// What's posted: what you wrote, after the bot it's for where you name
    /// none, and as its last line the page it's from, unless it stands with
    /// what that shows.
    pub fn whole(&self) -> String {
        let said = match &self.bot {
            Some(bot) => to_bot(bot, &self.text),
            None => self.text.clone(),
        };
        match self.about.and_then(About::line) {
            Some(line) => format!("{said}\n{line}"),
            None => said,
        }
    }
}

/// `text` for a page's bot, unless it already names someone outside code.
/// The shared reader keeps any first block whose meaning a same-line name
/// would change on its own line, in posted messages and restored drafts alike.
/// It reads what's posted, without the blanks around it: those before the
/// first line can decide whether that opens a quote or code.
pub fn to_bot(bot: &str, text: &str) -> String {
    let text = text.trim();
    if !mentions(text).is_empty() {
        return text.into();
    }
    let apart = if code::prefix_on_own_line(text) {
        '\n'
    } else {
        ' '
    };
    format!("@{bot}{apart}{text}")
}

/// The key a draft for `place` is kept by, or for `bot` there: nothing you
/// began to write to one bot is ever in the prompt to another.
pub fn draft_for(place: &str, bot: Option<&str>) -> String {
    match bot {
        Some(bot) => format!("@{bot} {place}"),
        None => place.into(),
    }
}

/// What a posted message did.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Posted {
    /// The bots it started, in the order asked.
    pub bots: Vec<String>,
    /// Those it only called the roll of (spec §6.2), which answer if they
    /// have something to say.
    pub asked: Vec<String>,
    /// The names after `@` that are nobody's.
    pub unknown: Vec<String>,
    /// Where it stands: where it was written, or on the card it names.
    pub channel: String,
    /// What came of it that no run says, in forged's words.
    pub note: Option<String>,
}

impl Posted {
    /// Whom it named that isn't there.
    pub fn unknown_names(&self) -> String {
        format!("no bot called @{}", self.unknown.join(", @"))
    }
}

/// The composer's text and what it is for.
#[derive(Debug, Clone, PartialEq)]
pub enum Composer {
    /// Text you type: a message, a `/` command or a `!` shell command.
    Draft(Writing),
    /// A message whose runs are shown, waiting for a second Enter.
    Confirm {
        text: Writing,
        /// What that Enter posts, as it was previewed.
        message: Outgoing,
        plan: Plan,
    },
    /// The command of the ask you are editing (spec §8.4).
    AskEdit { id: u64, text: Writing },
    /// Why you say no to an ask (spec §8.4).
    SayingNo { to: NoTo, text: Writing },
}

/// What the composer holds, and so what keys and Enter do with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComposerMode {
    Empty,
    /// A message, or a `/` command.
    Message,
    /// A message whose runs are shown, waiting for a second Enter.
    Confirm,
    /// A `!` command for your shell (spec §6.5).
    Shell,
    /// The command of the ask you are editing (spec §8.4).
    AskEdit(u64),
    /// Why you say no to this ask: words, whatever they start with.
    SayingNo(u64),
}

impl Default for Composer {
    fn default() -> Self {
        Self::Draft(Writing::default())
    }
}

impl From<&str> for Composer {
    fn from(text: &str) -> Self {
        Self::Draft(text.into())
    }
}

impl Composer {
    pub fn text(&self) -> &str {
        self.writing().text()
    }

    /// The text and where you are in it.
    pub fn writing(&self) -> &Writing {
        match self {
            Self::Draft(text)
            | Self::Confirm { text, .. }
            | Self::AskEdit { text, .. }
            | Self::SayingNo { text, .. } => text,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.text().is_empty()
    }

    /// What it holds. A draft is a shell command when it starts with `!`
    /// after any spaces, as Enter reads it.
    pub fn mode(&self) -> ComposerMode {
        match self {
            Self::AskEdit { id, .. } => ComposerMode::AskEdit(*id),
            Self::SayingNo { to, .. } => ComposerMode::SayingNo(to.id),
            Self::Confirm { .. } => ComposerMode::Confirm,
            Self::Draft(text) if text.text().is_empty() => ComposerMode::Empty,
            Self::Draft(text) if text.text().trim_start().starts_with('!') => ComposerMode::Shell,
            Self::Draft(_) => ComposerMode::Message,
        }
    }

    /// What a message would do, while you confirm it.
    pub fn plan(&self) -> Option<&Plan> {
        match self {
            Self::Confirm { plan, .. } => Some(plan),
            Self::Draft(_) | Self::AskEdit { .. } | Self::SayingNo { .. } => None,
        }
    }

    /// The message a second Enter posts, while you confirm it.
    pub fn confirming(&self) -> Option<&Outgoing> {
        match self {
            Self::Confirm { message, .. } => Some(message),
            Self::Draft(_) | Self::AskEdit { .. } | Self::SayingNo { .. } => None,
        }
    }

    /// Show what `message`, made of the draft, would do and wait for a
    /// second Enter.
    pub fn confirm(&mut self, message: Outgoing, plan: Plan) {
        if let Self::Draft(text) = self {
            *self = Self::Confirm {
                text: std::mem::take(text),
                message,
                plan,
            };
        }
    }

    /// Stop confirming: the message is a draft again.
    pub fn unconfirm(&mut self) {
        if let Self::Confirm { text, .. } = self {
            *self = Self::Draft(std::mem::take(text));
        }
    }

    /// Type a letter; a message being confirmed is a draft again.
    pub fn push(&mut self, c: char) {
        self.unconfirm();
        self.writing_mut().insert(c);
    }

    /// Whether what you write can have several lines: a message can and why
    /// you say no, a command is one.
    pub fn takes_lines(&self) -> bool {
        match self.mode() {
            ComposerMode::SayingNo(_) => true,
            ComposerMode::Message | ComposerMode::Confirm => {
                !self.text().trim_start().starts_with('/')
            }
            ComposerMode::Empty | ComposerMode::Shell | ComposerMode::AskEdit(_) => false,
        }
    }

    /// Start a new line, where what you write can have one; `false` where
    /// it can't.
    pub fn new_line(&mut self) -> bool {
        let takes = self.takes_lines();
        if takes {
            self.push('\n');
        }
        takes
    }

    /// Take away what's between the cursor and where `step` leads.
    pub fn delete(&mut self, step: Step) {
        self.unconfirm();
        self.writing_mut().delete(step);
    }

    pub fn go(&mut self, step: Step) {
        self.writing_mut().go(step);
    }

    /// Clear the text, keeping what it is for.
    pub fn clear(&mut self) {
        self.unconfirm();
        *self.writing_mut() = Writing::default();
    }

    /// The text, leaving an empty draft.
    pub fn take(&mut self) -> String {
        let text = std::mem::take(self.writing_mut());
        *self = Self::default();
        text.into_text()
    }

    /// Its rows, `width` columns wide, as they're drawn.
    pub fn rows(&self, width: usize) -> Vec<Range<usize>> {
        self.writing().rows(width, self.breaks())
    }

    /// Put the cursor at `column` of `row` of those rows.
    pub fn go_to(&mut self, width: usize, row: usize, column: usize) {
        let rows = self.rows(width);
        self.writing_mut().go_to(&rows, row, column);
    }

    /// Move `by` of those rows; `false` when there's none there.
    pub fn step_row(&mut self, by: isize, width: usize) -> bool {
        let breaks = self.breaks();
        self.writing_mut().step_row(by, width, breaks)
    }

    /// You write a message's lines yourself. A command a bot asked for says
    /// where it has line breaks (spec §8.4).
    fn breaks(&self) -> Breaks {
        match self {
            Self::Draft(_) | Self::Confirm { .. } | Self::SayingNo { .. } => Breaks::EndRows,
            Self::AskEdit { .. } => Breaks::Marked,
        }
    }

    fn writing_mut(&mut self) -> &mut Writing {
        match self {
            Self::Draft(text)
            | Self::Confirm { text, .. }
            | Self::AskEdit { text, .. }
            | Self::SayingNo { text, .. } => text,
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Whatever code you begin with, only the bot it's for is asked.
    #[test]
    fn a_message_to_a_pages_bot_that_starts_with_code_asks_that_bot_alone() {
        for (text, whole) in [
            ("```\n@qa\n```", "@developer\n```\n@qa\n```"),
            ("~~~ sh\n@qa", "@developer\n~~~ sh\n@qa"),
            ("> ```\n> @qa\n> ```", "@developer\n> ```\n> @qa\n> ```"),
            ("`ask @qa` why?", "@developer `ask @qa` why?"),
            ("why?\n```\n@qa\n```", "@developer why?\n```\n@qa\n```"),
        ] {
            let message = Outgoing {
                bot: Some("developer".into()),
                ..Outgoing::in_chat("all", text)
            };
            let said = message.whole();
            assert_eq!(said, whole);
            let named: Vec<&str> = mentions(&said).into_iter().map(|(_, n)| n).collect();
            assert_eq!(named, ["developer"], "{text:?}");
        }
    }

    /// Drafts whose first block cannot follow a name on the same line.
    pub(crate) fn structured_drafts() -> Vec<String> {
        let mut drafts = [
            "~~~sh | log\n---|---\n@developer #62\n~~~",
            "| A |\n|---|\n| ` @developer #62` |",
            "A | B\n-- | --\n` @developer #62` | x",
            "> | A |\n> |---|\n> | ` @developer #62` |",
            "> H | B\n-- | --\n| ` #62` | x |",
            "| ` #62` |",
            "> | ` #62` |",
            "[guide]: https://example.test/ ` #62`",
            "1. item\n    > ~~~\n    > @developer #62\n    > ~~~",
            "- item\n  ~~~\n@developer #62\n~~~",
            "> note\n> ~~~\n> @developer #62\n> ~~~",
            "# title <!--\n` #62` -->\n#63",
            "[^note]: text <!--\n` #62` -->\n#63",
            "<!--\n# title\n` #62` -->\n#63",
        ]
        .map(String::from)
        .to_vec();
        drafts.push(format!(
            "A {} | B\n-- | --{}",
            "a".repeat(1_000),
            "\n| ` #62` |".repeat(300)
        ));
        drafts
    }

    #[test]
    fn a_page_recipient_keeps_the_first_block_and_its_card_references() {
        for text in structured_drafts() {
            let message = Outgoing {
                bot: Some("qa".into()),
                ..Outgoing::in_chat("all", &text)
            };
            let posted = message.whole();
            assert_eq!(posted, format!("@qa\n{text}"), "{text:?}");
            assert_eq!(
                mentions(&posted)
                    .into_iter()
                    .map(|(_, name)| name)
                    .collect::<Vec<_>>(),
                ["qa"],
                "{text:?}"
            );
            assert_eq!(
                forge_text::card_spans(&posted)
                    .into_iter()
                    .map(|(_, n)| n)
                    .collect::<Vec<_>>(),
                forge_text::card_spans(&text)
                    .into_iter()
                    .map(|(_, n)| n)
                    .collect::<Vec<_>>(),
                "{text:?}"
            );
        }
    }

    #[test]
    fn a_page_recipient_keeps_ordinary_prose_and_mail_on_the_same_line() {
        for text in [
            "look at #63",
            "mail developer@example.test about #63",
            "one line\nanother with ` #62` and #63",
            "read A | B\nordinary prose, not a table",
            "- just one ` #62` item",
            "> just one ` #62` quote",
            "` @developer #62` is code",
            "plain first\n~~~\n@developer #62\n~~~",
        ] {
            let message = Outgoing {
                bot: Some("qa".into()),
                ..Outgoing::in_chat("all", text)
            };
            let posted = message.whole();
            assert_eq!(posted, format!("@qa {text}"));
            assert_eq!(
                mentions(&posted)
                    .into_iter()
                    .map(|(_, name)| name)
                    .collect::<Vec<_>>(),
                ["qa"],
                "{text:?}"
            );
            assert_eq!(
                forge_text::card_spans(&posted)
                    .into_iter()
                    .map(|(_, n)| n)
                    .collect::<Vec<_>>(),
                forge_text::card_spans(text)
                    .into_iter()
                    .map(|(_, n)| n)
                    .collect::<Vec<_>>(),
                "{text:?}"
            );
        }
    }

    #[test]
    fn adding_a_fallback_never_changes_the_names_or_cards_the_shared_reader_finds() {
        let leading_spaces = [
            "\u{3000}# title <!--\n` #62` -->\n#63",
            "\u{3000}<!--\n# title\n` #62` -->\n#63",
        ];
        for text in leading_spaces.map(String::from).into_iter().chain(
            forge_testkit::random::card_texts().flat_map(|text| [text.replace('@', ""), text]),
        ) {
            let message = Outgoing {
                bot: Some("qa".into()),
                ..Outgoing::in_chat("all", &text)
            };
            let posted = message.whole();
            // What's posted never has the blanks around a draft.
            let text = text.trim();
            let mut named: Vec<_> = mentions(text).into_iter().map(|(_, n)| n).collect();
            if named.is_empty() {
                named.push("qa");
            } else {
                assert_eq!(
                    posted, text,
                    "explicit names win without rewriting the draft"
                );
            }
            assert_eq!(
                mentions(&posted)
                    .into_iter()
                    .map(|(_, n)| n)
                    .collect::<Vec<_>>(),
                named,
                "{text:?}"
            );
            assert_eq!(
                forge_text::card_spans(&posted)
                    .into_iter()
                    .map(|(_, n)| n)
                    .collect::<Vec<_>>(),
                forge_text::card_spans(text)
                    .into_iter()
                    .map(|(_, n)| n)
                    .collect::<Vec<_>>(),
                "{text:?}"
            );
        }
    }

    #[test]
    fn a_pipe_in_a_fence_cannot_replace_the_explicit_recipient_with_the_page_bot() {
        let text = "~~~sh | log\n---|---\n@qa #62\n~~~\n@lead #63";
        let message = Outgoing {
            bot: Some("qa".into()),
            ..Outgoing::in_chat("all", text)
        };
        let posted = message.whole();
        assert_eq!(
            posted, text,
            "an explicit name outside code wins without rewriting the draft"
        );
        assert_eq!(
            mentions(&posted)
                .into_iter()
                .map(|(_, name)| name)
                .collect::<Vec<_>>(),
            ["lead"]
        );
        assert_eq!(
            forge_text::card_spans(&posted)
                .into_iter()
                .map(|(_, number)| number)
                .collect::<Vec<_>>(),
            [63]
        );
    }

    #[test]
    fn the_composer_has_one_mode_and_reads_a_shell_command_as_enter_does() {
        let mut c = Composer::default();
        assert_eq!(c.mode(), ComposerMode::Empty);
        c.push(' ');
        assert_eq!(c.mode(), ComposerMode::Message, "spaces are writing");
        for ch in "!ls".chars() {
            c.push(ch);
        }
        assert_eq!(c.mode(), ComposerMode::Shell, "` !ls` runs `ls`");
        let mut c = Composer::from("hi @developer");
        assert_eq!(c.mode(), ComposerMode::Message);
        c.confirm(Outgoing::in_chat("all", "hi @developer"), Plan::default());
        assert_eq!(c.mode(), ComposerMode::Confirm);
        c.push('!');
        assert_eq!(
            (c.mode(), c.text()),
            (ComposerMode::Message, "hi @developer!"),
            "typing ends the confirm"
        );
        let mut c = Composer::AskEdit {
            id: 4,
            text: "!ls".into(),
        };
        assert_eq!(c.mode(), ComposerMode::AskEdit(4), "an ask edit wins");
        c.clear();
        assert_eq!(c.mode(), ComposerMode::AskEdit(4));
        assert_eq!(c.take(), "");
        assert_eq!(c, Composer::default());
    }
}
