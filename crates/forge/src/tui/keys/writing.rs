//! The keys of what you write at the bottom of a chat (spec §17.3): moving
//! in it, taking letters away, new lines, and `↑` for a message you sent
//! before. `composer` says what each does to the text.

use crate::tui::app::App;
use crate::tui::composer::{Composer, Step};
use crate::tui::messages::Author;
use crate::tui::view;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// Which of your messages is before or after the one in the composer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sent {
    Before,
    After,
}

impl App {
    /// A key that changes the text or moves in it, the same whatever the
    /// composer holds.
    pub(super) fn write(&mut self, key: KeyEvent) {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        let step = |one, word| if ctrl || alt { word } else { one };
        match key.code {
            KeyCode::Left => self.composer.go(step(Step::Left, Step::WordLeft)),
            KeyCode::Right => self.composer.go(step(Step::Right, Step::WordRight)),
            KeyCode::Home => self.composer.go(Step::Home),
            KeyCode::End => self.composer.go(Step::End),
            KeyCode::Backspace => self.composer.delete(step(Step::Left, Step::WordLeft)),
            KeyCode::Delete => self.composer.delete(step(Step::Right, Step::WordRight)),
            KeyCode::Char('a') if ctrl => self.composer.go(Step::Home),
            KeyCode::Char('e') if ctrl => self.composer.go(Step::End),
            KeyCode::Char('w') if ctrl => self.composer.delete(Step::WordLeft),
            KeyCode::Char('u') if ctrl => self.composer.clear(),
            // What Terminal.app and iTerm2 send for option and an arrow.
            KeyCode::Char('b') if alt => self.composer.go(Step::WordLeft),
            KeyCode::Char('f') if alt => self.composer.go(Step::WordRight),
            KeyCode::Char(c) if !ctrl => self.composer.push(c),
            _ => {}
        }
    }

    /// Whether this `⏎` starts a new line instead of sending: with alt or
    /// shift where the terminal says so, or after a `\`, which works in any
    /// terminal.
    pub(super) fn starts_a_line(&self, key: KeyEvent) -> bool {
        let held = KeyModifiers::ALT | KeyModifiers::SHIFT;
        key.modifiers.intersects(held) || self.after_a_backslash()
    }

    /// Whether you're after a `\` in a message; in a command it's the
    /// command's.
    fn after_a_backslash(&self) -> bool {
        self.composer.takes_lines() && self.composer.writing().around().0.ends_with('\\')
    }

    /// Start a line; the `\` that asked for it goes.
    pub(super) fn new_line(&mut self) {
        if self.after_a_backslash() {
            self.composer.delete(Step::Left);
        }
        self.composer.new_line();
    }

    /// Move `by` rows in the text as it's drawn; `false` when there's no
    /// row there.
    pub(super) fn step_row(&mut self, by: isize) -> bool {
        let width = view::composer_width(self);
        self.composer.step_row(by, width)
    }

    /// `↑`: the row above, or, with nothing of your own in the composer,
    /// the message you sent here before; from the first row of a draft, its
    /// start.
    pub(super) fn up(&mut self) {
        if !self.step_row(-1) && !self.recall(Sent::Before) {
            self.composer.go(Step::Home);
        }
    }

    /// `↓`: the row below, or the message you sent after the one `↑`
    /// brought back; from the last row of a draft, its end.
    pub(super) fn down(&mut self) {
        if !self.step_row(1) && !self.recall(Sent::After) {
            self.composer.go(Step::End);
        }
    }

    /// Whether `↑` brings back a message you sent here.
    pub(super) fn recalls(&self) -> bool {
        self.composer.is_empty() && self.sent(Sent::Before).is_some()
    }

    /// Put the message you sent before or after the one in the composer
    /// there; past the newest, nothing. `false` when what's there is a
    /// draft of your own, which stays.
    fn recall(&mut self, which: Sent) -> bool {
        if !self.composer.is_empty() && self.recalled_at().is_none() {
            return false;
        }
        match (self.sent(which), which) {
            (Some((seq, text)), _) => {
                // What it ends in is written: nothing to complete.
                self.completing.closed = Some(text.clone());
                self.composer = Composer::Draft(text.into());
                self.recalled = Some(seq);
            }
            (None, Sent::After) => {
                self.composer = Composer::default();
                self.recalled = None;
            }
            (None, Sent::Before) => {}
        }
        true
    }

    /// The message `↑` brought back that is in the composer now, unchanged.
    fn recalled_at(&self) -> Option<i64> {
        let mut yours = self.yours();
        let recalled = yours.find(|(seq, _)| Some(*seq) == self.recalled)?;
        (recalled.1 == self.composer.text()).then_some(recalled.0)
    }

    /// The message before or after the one in the composer, among those you
    /// sent here, leaving out any that says the same.
    fn sent(&self, which: Sent) -> Option<(i64, String)> {
        let here = self.recalled_at();
        let other = |(_, text): &(i64, &str)| *text != self.composer.text();
        let found = match (which, here) {
            (Sent::Before, None) => self.yours().next_back(),
            (Sent::Before, Some(here)) => {
                let mut before = self.yours().filter(|(seq, _)| *seq < here);
                before.rfind(other)
            }
            (Sent::After, Some(here)) => {
                let mut after = self.yours().filter(|(seq, _)| *seq > here);
                after.find(other)
            }
            (Sent::After, None) => None,
        };
        found.map(|(seq, text)| (seq, text.to_string()))
    }

    /// Your messages in the open channel, oldest first, as far back as
    /// they're loaded.
    fn yours(&self) -> impl DoubleEndedIterator<Item = (i64, &str)> {
        self.entries()
            .iter()
            .filter(|e| e.kind == Author::You)
            .filter_map(|e| Some((e.seq?, e.text.as_str())))
    }
}

#[cfg(test)]
mod tests {
    use crate::tui::app::tests::{message, posted};
    use crate::tui::app::{App, ComposerMode, Effect, Focus, Request};
    use crate::tui::keys::tests::{press, type_text, with_bots};
    use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    fn held(app: &mut App, modifiers: KeyModifiers, code: KeyCode) -> Vec<Effect> {
        app.key(KeyEvent::new(code, modifiers))
    }

    /// #all with three messages of yours, a bot's among them.
    fn talked() -> App {
        let mut app = with_bots();
        for (seq, author, kind, text) in [
            (1, "you", "you", "fix the build"),
            (2, "developer", "bot", "Done."),
            (3, "you", "you", "and the docs\nplease"),
            (4, "you", "you", "and the docs\nplease"),
        ] {
            app.update(posted(seq, &message(seq, "all", author, kind, text)));
        }
        app
    }

    #[test]
    fn you_write_where_the_cursor_is() {
        let mut app = with_bots();
        type_text(&mut app, "fix build");
        held(&mut app, KeyModifiers::ALT, KeyCode::Left);
        type_text(&mut app, "the ");
        assert_eq!(app.composer.text(), "fix the build");
        press(&mut app, KeyCode::Home);
        press(&mut app, KeyCode::Delete);
        type_text(&mut app, "F");
        held(&mut app, KeyModifiers::CONTROL, KeyCode::Char('e'));
        held(&mut app, KeyModifiers::CONTROL, KeyCode::Char('w'));
        type_text(&mut app, "docs");
        assert_eq!(app.composer.text(), "Fix the docs");
        press(&mut app, KeyCode::Left);
        press(&mut app, KeyCode::Backspace);
        assert_eq!(app.composer.text(), "Fix the dos");
        held(&mut app, KeyModifiers::CONTROL, KeyCode::Char('u'));
        assert!(app.composer.is_empty());
    }

    #[test]
    fn a_message_has_lines_and_a_command_has_one() {
        for modifiers in [KeyModifiers::ALT, KeyModifiers::SHIFT] {
            let mut app = with_bots();
            type_text(&mut app, "one");
            assert!(held(&mut app, modifiers, KeyCode::Enter).is_empty());
            type_text(&mut app, "two");
            assert_eq!(app.composer.text(), "one\ntwo");
        }
        // In a terminal that doesn't say alt was held.
        let mut app = with_bots();
        type_text(&mut app, "one\\");
        assert!(press(&mut app, KeyCode::Enter).is_empty());
        type_text(&mut app, "two");
        assert_eq!(app.composer.text(), "one\ntwo");
        let sent = Effect::Request(Request::Post {
            channel: "all".into(),
            text: "one\ntwo".into(),
        });
        assert_eq!(press(&mut app, KeyCode::Enter), [sent]);

        for command in ["!ls", "/runs"] {
            let mut app = with_bots();
            type_text(&mut app, command);
            assert!(held(&mut app, KeyModifiers::ALT, KeyCode::Enter).is_empty());
            assert_eq!(app.composer.text(), command, "not run, and one line");
        }
        // Its `\` goes to your shell.
        let mut app = with_bots();
        type_text(&mut app, "!echo a\\");
        assert!(matches!(
            press(&mut app, KeyCode::Enter).as_slice(),
            [Effect::Shell { command, .. }, ..] if command == "echo a\\"
        ));
    }

    #[test]
    fn a_paste_keeps_its_lines_in_a_message_only() {
        let mut app = with_bots();
        assert!(app.paste("one\r\n  two\tthree\rfour\n\n").is_empty());
        assert_eq!(app.composer.text(), "one\n  two three\nfour");
        for command in ["!", "/"] {
            let mut app = with_bots();
            type_text(&mut app, command);
            app.paste("a\nb\n");
            assert_eq!(app.composer.text(), format!("{command}a b"));
        }
    }

    #[test]
    fn up_brings_back_what_you_sent_here_and_down_goes_on() {
        let mut app = talked();
        press(&mut app, KeyCode::Up);
        assert_eq!(app.composer.text(), "and the docs\nplease");
        // Up its rows first; then what you said before, not the same again.
        press(&mut app, KeyCode::Up);
        assert_eq!(app.composer.text(), "and the docs\nplease");
        press(&mut app, KeyCode::Up);
        assert_eq!(app.composer.text(), "fix the build");
        press(&mut app, KeyCode::Up);
        assert_eq!(app.composer.text(), "fix the build", "there's no older one");
        press(&mut app, KeyCode::Down);
        assert_eq!(app.composer.text(), "and the docs\nplease");
        press(&mut app, KeyCode::Down);
        assert!(app.composer.is_empty(), "past the newest");
        press(&mut app, KeyCode::Down);
        assert!(app.composer.is_empty());
    }

    #[test]
    fn a_draft_of_your_own_is_never_replaced() {
        let mut app = talked();
        type_text(&mut app, "wait");
        press(&mut app, KeyCode::Up);
        type_text(&mut app, ">");
        assert_eq!(app.composer.text(), ">wait", "up goes to its start");
        press(&mut app, KeyCode::Down);
        type_text(&mut app, "<");
        assert_eq!(app.composer.text(), ">wait<");
        // Nor one made of a message you brought back.
        let mut app = talked();
        press(&mut app, KeyCode::Up);
        type_text(&mut app, "!");
        for key in [KeyCode::Up, KeyCode::Up, KeyCode::Up, KeyCode::Down] {
            press(&mut app, key);
        }
        assert_eq!(app.composer.text(), "and the docs\nplease!");
    }

    /// `⏎` sends a message brought back as it sends one you typed: a bot
    /// it asks starts only after the second (spec §6.2).
    #[test]
    fn a_message_brought_back_asks_before_it_starts_a_bot() {
        let mut app = with_bots();
        app.update(posted(1, &message(1, "all", "you", "you", "hi @developer")));
        press(&mut app, KeyCode::Up);
        assert_eq!(app.composer.text(), "hi @developer");
        assert!(app.completion().is_none(), "it's written: no list");
        let effects = press(&mut app, KeyCode::Enter);
        assert!(
            matches!(
                effects.as_slice(),
                [Effect::Request(Request::Preview { .. })]
            ),
            "{effects:?}"
        );
        assert_eq!(app.composer_mode(), ComposerMode::Message);
    }

    #[test]
    fn no_list_shows_while_you_change_a_word_before_the_end() {
        let mut app = with_bots();
        type_text(&mut app, "@dev");
        assert!(app.completion().is_some());
        press(&mut app, KeyCode::Left);
        assert!(app.completion().is_none());
        press(&mut app, KeyCode::End);
        assert!(app.completion().is_some());
        assert_eq!(app.focus, Focus::Typing);
    }

    #[test]
    fn an_edited_command_stays_on_one_line() {
        use crate::tui::keys::asks::tests::{ask, show};
        let mut app = with_bots();
        show(&mut app, vec![ask(7, "all", "cargo test", &["cargo test"])]);
        press(&mut app, KeyCode::Char('e'));
        assert!(held(&mut app, KeyModifiers::ALT, KeyCode::Enter).is_empty());
        assert_eq!(app.composer_mode(), ComposerMode::AskEdit(7), "not kept");
        press(&mut app, KeyCode::Up);
        held(&mut app, KeyModifiers::CONTROL, KeyCode::Char('a'));
        type_text(&mut app, "env ");
        assert_eq!(app.composer.text(), "env cargo test");
    }
}
