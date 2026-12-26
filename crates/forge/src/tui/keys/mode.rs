//! Who takes a key now (spec §17.3), worked out in one place: the keys
//! (`App::handle`) and the footer (`hints`) both match on it, so they can't
//! disagree on which keys are live.

use crate::tui::app::{App, ComposerMode, Focus, Part, Screen};
use crate::tui::completion::What;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyMode {
    /// Asked over the page before something goes: `y` or not.
    Warning,
    /// A command's form over the page.
    Form,
    /// Editing an ask's command in the composer.
    AskEdit(u64),
    /// An ask's card in the chat (spec §17.3, focused card). It takes the
    /// keys once it has been on screen long enough to be seen; until then
    /// they go where they would without it.
    Card { id: u64, settled: bool },
    /// `/install`'s form in the chat: like a card, it takes the keys once
    /// its preview has been on screen long enough to be seen.
    Install { settled: bool },
    /// Writing the folders of the first factory, in the chat's place.
    NewFactory,
    /// First launch's form in the chat, the same way.
    Launch { settled: bool },
    /// Writing in the composer with the completion list open.
    Completing(What),
    /// Writing in the composer.
    Typing(ComposerMode),
    /// Moving between screens, projects and bots.
    Navigating(Screen),
    /// In a screen's own list, a project's cards in its chat: letters act on
    /// what's selected.
    Within(Screen),
    /// In what stands beside a project's list: the text of a card.
    Reading,
    /// In a screen's own list, writing or changing: the log's search, a
    /// secret's value, a list's width. Letters are text, or nothing.
    Entering(Screen),
}

impl KeyMode {
    /// Whether `/` (commands) and `!` (the shell) are live: everywhere but
    /// where letters are text or answer something.
    pub fn commands_and_shell(self) -> bool {
        matches!(self, Self::Navigating(_) | Self::Within(_) | Self::Reading)
    }

    /// Whether `⇧tab` hides the prompt and shows it again: in the prompt
    /// and in the screen over it. Asks and forms have `⇧tab` for
    /// themselves, and what's being filled in a list isn't left by it.
    pub fn switches_prompt(self) -> bool {
        matches!(
            self,
            Self::Navigating(_) | Self::Within(_) | Self::Reading | Self::Typing(_)
        )
    }
}

impl App {
    /// The mode the keys are in now.
    pub fn key_mode(&self) -> KeyMode {
        if let Some(dialog) = &self.dialog {
            return dialog.mode();
        }
        if let ComposerMode::AskEdit(id) = self.composer_mode() {
            return KeyMode::AskEdit(id);
        }
        if self.new_factory_form().is_some() && self.focus == Focus::Typing {
            return KeyMode::NewFactory;
        }
        if self.install_form().is_some() {
            return KeyMode::Install {
                settled: self.install_settled(),
            };
        }
        if self.launch_form().is_some() {
            return KeyMode::Launch {
                settled: self.launch_settled(),
            };
        }
        // Waiting's selected ask is answered in its list, and one beside a
        // project's list only once you've gone into it.
        if self.screen != Screen::Waiting
            && self.ask_has_keys()
            && let Some(card) = self.card()
        {
            let id = card.id;
            let settled = self.live_card() == Some(id);
            return KeyMode::Card { id, settled };
        }
        self.focus_mode()
    }

    /// The mode the focus gives, as if no card were shown. A focus the
    /// screen doesn't have is read as the nearest it has.
    pub fn focus_mode(&self) -> KeyMode {
        let focus = match self.nearest(self.focus) {
            // There's no prompt under a page until there's a factory.
            Focus::Typing if self.screen != Screen::Chat && !self.has_page_prompt() => {
                Focus::Within
            }
            focus => focus,
        };
        match focus {
            Focus::Typing => match self.completion() {
                Some(list) => KeyMode::Completing(list.what),
                None => KeyMode::Typing(self.composer_mode()),
            },
            Focus::Navigating => KeyMode::Navigating(self.screen),
            Focus::Reading => KeyMode::Reading,
            Focus::Within if self.nothing_to_show() => KeyMode::Navigating(self.screen),
            Focus::Within if self.entering() => KeyMode::Entering(self.screen),
            Focus::Within => KeyMode::Within(self.screen),
        }
    }

    /// Whether the screen's list is writing or changing something.
    fn entering(&self) -> bool {
        match self.screen {
            Screen::Factory => self.factory.part == Part::Log && self.log.typing.is_some(),
            Screen::Settings => self.secrets.entering.is_some() || self.settings.resizing.is_some(),
            Screen::Chat
            | Screen::Projects
            | Screen::Board
            | Screen::Waiting
            | Screen::Files
            | Screen::Memory => false,
        }
    }
}

#[cfg(test)]
mod fit;
#[cfg(test)]
mod held;
#[cfg(test)]
mod silent;

#[cfg(test)]
pub(crate) mod tests;
