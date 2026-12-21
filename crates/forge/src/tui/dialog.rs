//! What Forge asks over the page, whichever it is, until a key ends it: a
//! warning before something goes for good (spec §17.3, "delete
//! (confirms)"), or a command's [`form`]. It has every key but `^q`, and
//! neither a paste nor the mouse answers a warning or sends a form.

pub mod form;

use super::app::{App, Effect, Request};
use super::commands::{Ran, Refusal};
use super::keys::KeyMode;
use forge_proto::{ChannelChange, RunStatus};
use ratatui::crossterm::event::{KeyCode, KeyEvent};

/// What's asked over the page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Dialog {
    Warning(Warning),
    Form(form::Form),
}

impl Dialog {
    /// The mode the keys are in while it's open.
    pub fn mode(&self) -> KeyMode {
        match self {
            Self::Warning(_) => KeyMode::Warning,
            Self::Form(_) => KeyMode::Form,
        }
    }
}

/// What's about to go, and what `y` does about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Warning {
    /// The question: `Remove #ops?`
    pub asks: String,
    /// What's lost.
    pub goes: String,
    pub stays: String,
    /// What `y` does: `remove #ops`.
    pub act: String,
    /// The same in two words, for the footer.
    pub does: &'static str,
    about: About,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum About {
    Channel(String),
    /// A run, and whether it had stopped halfway when you were asked.
    Run {
        number: u64,
        interrupted: bool,
    },
}

impl App {
    /// Ask before the channel `name` goes. `#all` and a bot's chat never
    /// do: forged says why.
    pub(super) fn warn_of_channel(&mut self, name: &str) -> Ran {
        if name == "all" || name.starts_with('@') {
            return Ok(remove(name));
        }
        if !self.channels.iter().any(|c| c == name) {
            let why = format!("there's no #{name} to remove");
            return Err(Refusal::Why(why));
        }
        self.dialog = Some(Dialog::Warning(Warning {
            asks: format!("Remove #{name}?"),
            goes: "The channel, from the sidebar. Its bots stop reading it.".into(),
            stays: format!(
                "Its messages. A channel made again as #{name} shows them to whoever is in it."
            ),
            act: format!("remove #{name}"),
            does: "remove it",
            about: About::Channel(name.to_string()),
        }));
        Ok(Vec::new())
    }

    /// Ask before run `number` is discarded. One that has ended has
    /// nothing to lose: forged says so.
    pub(super) fn warn_of_discard(&mut self, number: u64) -> Vec<Effect> {
        let status = self.status_of(number);
        let ended = |s: RunStatus| !s.is_active() && s != RunStatus::Interrupted;
        if status.is_some_and(ended) {
            return vec![Effect::Request(Request::Discard(number))];
        }
        self.dialog = Some(Dialog::Warning(Warning {
            asks: format!("Discard run #{number}?"),
            goes: "The run: it can't be resumed. If it had a worktree of its own, that goes too, \
                   with every change it hadn't committed."
                .into(),
            stays: "What it wrote in the chat.".into(),
            act: format!("discard run #{number}"),
            does: "discard it",
            about: About::Run {
                number,
                interrupted: status == Some(RunStatus::Interrupted),
            },
        }));
        Vec::new()
    }

    /// A key while a warning is open: `y` does it, any other keeps it.
    pub(super) fn warning_key(&mut self, key: KeyEvent) -> Vec<Effect> {
        let Some(Dialog::Warning(warning)) = self.dialog.take() else {
            return Vec::new();
        };
        if key.code != KeyCode::Char('y') || !key.modifiers.is_empty() {
            return Vec::new();
        }
        // What you were asked about may have changed while you read.
        match warning.about {
            About::Channel(name) if self.channels.contains(&name) => remove(&name),
            About::Channel(name) => {
                self.note(&format!("#{name} is gone already"));
                Vec::new()
            }
            About::Run {
                number,
                interrupted,
            } if interrupted == (self.status_of(number) == Some(RunStatus::Interrupted)) => {
                vec![Effect::Request(Request::Discard(number))]
            }
            About::Run { number, .. } => {
                self.note(&format!(
                    "run #{number} went on or stopped while you were asked; it isn't discarded"
                ));
                Vec::new()
            }
        }
    }

    fn status_of(&self, run: u64) -> Option<RunStatus> {
        let run = self.runs.iter().find(|r| r.number == run)?;
        Some(run.status)
    }
}

/// Take the channel `name` out, for forged to do or refuse.
fn remove(name: &str) -> Vec<Effect> {
    vec![Effect::Request(Request::ChangeChannel {
        name: name.to_string(),
        change: ChannelChange::Remove {},
    })]
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::tui::app::{Focus, Msg, Screen};
    use crate::tui::keys::tests::{press, run, type_text, with_bots};
    use crate::tui::mouse::tests::click;
    use crate::tui::view::tests::screen;
    use crate::tui::wheel::Turn;
    use forge_proto::ChannelInfo;
    use ratatui::crossterm::event::KeyModifiers;
    use ratatui::layout::Position;

    /// The factory's bots, `#all` and a channel `name`.
    fn with_channel(name: &str) -> App {
        let mut app = with_bots();
        let made = ChannelInfo {
            name: name.into(),
            members: vec!["qa".into()],
            default_bot: None,
            instructions: None,
        };
        app.update(Msg::ChannelMade(made));
        app
    }

    /// In the chat, asked whether `#ops` goes.
    pub fn removing() -> App {
        let mut app = with_channel("ops");
        app.update(Msg::Resized {
            width: 108,
            height: 40,
        });
        type_text(&mut app, "/remove-channel ops");
        assert!(press(&mut app, KeyCode::Enter).is_empty(), "it asks first");
        app
    }

    /// On Runs, asked whether the interrupted run 7 goes.
    pub fn discarding() -> App {
        let mut app = with_channel("ops");
        app.update(Msg::Runs(vec![run(7, "all", RunStatus::Interrupted)]));
        app.show(Screen::Runs, Focus::Within);
        assert!(
            press(&mut app, KeyCode::Char('d')).is_empty(),
            "it asks first"
        );
        app
    }

    fn sent(effects: &[Effect]) -> Option<&Request> {
        match effects {
            [Effect::Request(request)] => Some(request),
            _ => None,
        }
    }

    #[test]
    fn a_channel_goes_only_after_y() {
        let mut app = removing();
        let shot = screen(&app, 108, 40);
        assert!(shot.contains("Remove #ops?"), "{shot}");
        assert!(shot.contains("stays  Its messages."), "{shot}");
        let effects = press(&mut app, KeyCode::Char('y'));
        assert!(
            matches!(sent(&effects), Some(Request::ChangeChannel { name, change: ChannelChange::Remove {} })
                if name == "ops"),
            "{effects:?}"
        );
        assert_eq!(app.dialog, None);
        assert!(press(&mut app, KeyCode::Char('y')).is_empty(), "once");
    }

    /// `⏎` above all: you pressed it to send the command.
    #[test]
    fn every_other_key_keeps_it() {
        for warned in [removing, discarding] {
            for code in [
                KeyCode::Enter,
                KeyCode::Esc,
                KeyCode::Char('n'),
                KeyCode::Char('Y'),
                KeyCode::Char('d'),
                KeyCode::Char(' '),
                KeyCode::Tab,
                KeyCode::Down,
                KeyCode::PageUp,
            ] {
                let mut app = warned();
                assert!(press(&mut app, code).is_empty(), "{code:?}");
                assert_eq!(app.dialog, None, "{code:?}");
            }
            for held in [KeyModifiers::CONTROL, KeyModifiers::ALT] {
                let mut app = warned();
                let key = KeyEvent::new(KeyCode::Char('y'), held);
                assert!(app.key(key).is_empty(), "{held:?}");
                let mut app = warned();
                let key = KeyEvent::new(KeyCode::Char('c'), held);
                assert!(app.key(key).is_empty(), "^c stops no run under it");
            }
        }
    }

    #[test]
    fn a_paste_or_the_mouse_answers_no_warning() {
        for warned in [removing, discarding] {
            let mut app = warned();
            app.update(Msg::Resized {
                width: 80,
                height: 24,
            });
            assert!(app.paste("y").is_empty());
            assert!(app.paste("y\n").is_empty());
            screen(&app, 80, 24);
            for at in (0..24).flat_map(|y| (0..80).map(move |x| Position::new(x, y))) {
                assert!(click(&mut app, at).is_empty(), "{at:?}");
                assert!(app.wheel(Turn { at, notches: 1 }).is_empty(), "{at:?}");
            }
            assert!(app.dialog.is_some(), "it still asks");
        }
    }

    #[test]
    fn what_changed_while_you_were_asked_stays_as_it_is() {
        let mut app = removing();
        app.update(Msg::Channels(Vec::new()));
        assert!(press(&mut app, KeyCode::Char('y')).is_empty());
        let note = app.entries().last().map(|e| e.text.clone());
        assert_eq!(note.as_deref(), Some("#ops is gone already"));

        let mut app = discarding();
        app.update(Msg::Runs(vec![run(7, "all", RunStatus::Running)]));
        assert!(press(&mut app, KeyCode::Char('y')).is_empty());
    }

    #[test]
    fn a_run_is_discarded_only_after_y_by_its_key_or_its_command() {
        let mut app = discarding();
        let effects = press(&mut app, KeyCode::Char('y'));
        assert_eq!(sent(&effects), Some(&Request::Discard(7)));

        type_text(&mut app, "/discard 7");
        assert!(press(&mut app, KeyCode::Enter).is_empty());
        assert!(app.dialog.is_some());
        let effects = press(&mut app, KeyCode::Char('y'));
        assert_eq!(sent(&effects), Some(&Request::Discard(7)));
    }

    /// Nothing goes for these: forged only says why not.
    #[test]
    fn what_cant_go_isnt_warned_of() {
        let mut app = with_channel("ops");
        app.update(Msg::Runs(vec![run(7, "all", RunStatus::Completed)]));
        assert_eq!(app.warn_of_channel("all").map(|e| e.len()), Ok(1));
        assert_eq!(app.warn_of_discard(7).len(), 1);
        assert_eq!(
            app.warn_of_channel("nope"),
            Err(Refusal::Why("there's no #nope to remove".into()))
        );
        assert_eq!(app.dialog, None);
    }
}
