//! What you are writing at the bottom of a chat (spec §6): a draft, a
//! message whose runs you are confirming, or the command of an ask you are
//! editing. One value, so what keys and Enter do is read from one place.

use forge_proto::PlannedRun;

/// The composer's text and what it is for.
#[derive(Debug, Clone, PartialEq)]
pub enum Composer {
    /// Text you type: a message, a `/` command or a `!` shell command.
    Draft(String),
    /// A message whose runs are shown, waiting for a second Enter.
    Confirm { text: String, runs: Vec<PlannedRun> },
    /// The command of the ask you are editing (spec §8.4).
    AskEdit { id: u64, text: String },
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
}

impl Default for Composer {
    fn default() -> Self {
        Self::Draft(String::new())
    }
}

impl From<&str> for Composer {
    fn from(text: &str) -> Self {
        Self::Draft(text.to_string())
    }
}

impl Composer {
    pub fn text(&self) -> &str {
        match self {
            Self::Draft(text) | Self::Confirm { text, .. } | Self::AskEdit { text, .. } => text,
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
            Self::Confirm { .. } => ComposerMode::Confirm,
            Self::Draft(text) if text.is_empty() => ComposerMode::Empty,
            Self::Draft(text) if text.trim_start().starts_with('!') => ComposerMode::Shell,
            Self::Draft(_) => ComposerMode::Message,
        }
    }

    /// The runs a message would start, while you confirm it.
    pub fn runs(&self) -> Option<&[PlannedRun]> {
        match self {
            Self::Confirm { runs, .. } => Some(runs),
            Self::Draft(_) | Self::AskEdit { .. } => None,
        }
    }

    /// Show the runs a draft would start and wait for a second Enter.
    pub fn confirm(&mut self, runs: Vec<PlannedRun>) {
        if let Self::Draft(text) = self {
            *self = Self::Confirm {
                text: std::mem::take(text),
                runs,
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
        self.text_mut().push(c);
    }

    pub fn pop(&mut self) {
        self.unconfirm();
        self.text_mut().pop();
    }

    /// Clear the text, keeping what it is for.
    pub fn clear(&mut self) {
        self.unconfirm();
        self.text_mut().clear();
    }

    /// The text, leaving an empty draft.
    pub fn take(&mut self) -> String {
        let text = std::mem::take(self.text_mut());
        *self = Self::default();
        text
    }

    fn text_mut(&mut self) -> &mut String {
        match self {
            Self::Draft(text) | Self::Confirm { text, .. } | Self::AskEdit { text, .. } => text,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        c.confirm(Vec::new());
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
