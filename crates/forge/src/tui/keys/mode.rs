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
    /// Factory provider/model draft with an explicit save action.
    ModelSettings,
    /// Editing an ask's command in the composer.
    AskEdit(u64),
    /// Writing why you say no to an ask in the composer.
    SayingNo(u64),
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
    /// Out of the page, or on one that has nothing to show yet: the arrows go
    /// to other places and views.
    Navigating(Screen),
    /// In a screen's own list or text: letters act on what's selected.
    Within(Screen),
    /// In a screen's own list, writing: the log's search, a secret's value
    /// or a setting's number. Letters are text.
    Entering(Screen),
}

impl KeyMode {
    /// Whether `/` (commands) and `!` (the shell) are live: everywhere but
    /// where letters are text or answer something.
    pub fn commands_and_shell(self) -> bool {
        matches!(self, Self::Navigating(_) | Self::Within(_))
    }

    /// Whether `⇧tab` hides the prompt and shows it again: in the prompt
    /// and in the screen over it. Asks and forms have `⇧tab` for
    /// themselves, and what's being filled in a list isn't left by it.
    pub fn switches_prompt(self) -> bool {
        matches!(
            self,
            Self::Navigating(_) | Self::Within(_) | Self::Typing(_)
        )
    }
}

impl App {
    /// The mode the keys are in now.
    pub fn key_mode(&self) -> KeyMode {
        if let Some(dialog) = &self.dialog {
            return dialog.mode();
        }
        if self.settings.models.form.is_some() {
            return KeyMode::ModelSettings;
        }
        match self.composer_mode() {
            ComposerMode::AskEdit(id) => return KeyMode::AskEdit(id),
            ComposerMode::SayingNo(id) => return KeyMode::SayingNo(id),
            _ => {}
        }
        if self.new_factory_form().is_some() && self.focus() == Focus::Typing {
            return KeyMode::NewFactory;
        }
        if self.out_of_the_page() {
            return self.focus_mode();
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
        // Waiting's selected ask is answered in its list.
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

    /// Whether the ask on screen has the keys: one on a card's page, and all
    /// of Waiting's, stand there as you write under them, and so does one
    /// anywhere as you write why you say no to it.
    pub fn ask_has_keys(&self) -> bool {
        let writes_under_it = self.screen != Screen::Chat || self.no_to().is_some();
        let writes = writes_under_it && self.focus() == Focus::Typing;
        !self.out_of_the_page() && !writes
    }

    /// The mode the focus gives, as if no card were shown.
    pub fn focus_mode(&self) -> KeyMode {
        let focus = match self.focus() {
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
            Focus::Navigating | Focus::Places => KeyMode::Navigating(self.screen),
            Focus::Within if self.nothing_to_show() => KeyMode::Navigating(self.screen),
            Focus::Within if self.entering() => KeyMode::Entering(self.screen),
            Focus::Within => KeyMode::Within(self.screen),
        }
    }

    /// Whether the screen's list is writing something.
    fn entering(&self) -> bool {
        match self.screen {
            Screen::Factory => self.factory.part == Part::Log && self.log.typing.is_some(),
            Screen::Settings => self.secrets.takes_every_key() || self.at_once.typed().is_some(),
            _ => false,
        }
    }
}

#[cfg(test)]
mod fit;
#[cfg(test)]
pub(crate) mod fixtures;
#[cfg(test)]
mod held;
#[cfg(test)]
mod silent;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod words;
