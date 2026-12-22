//! What Forge asks over the page, whichever it is, until a key ends it: a
//! warning before something goes for good (spec §17.3, "delete
//! (confirms)"), or a command's [`form`]. It has every key but `^q`, and
//! neither a paste nor the mouse answers a warning or sends a form.

pub mod form;

use super::app::{App, Effect, Request};
use super::commands::{Ran, Refusal};
use super::keys::KeyMode;
use super::memory::MemoryCall;
use super::secrets::{Item, SecretCall, connectable};
use super::settings::lines::Line;
use forge::columns::fitted;
use forge::text::{all_of, closed_up, one_line};
use forge_proto::{ChannelChange, McpConnect, McpServerInfo, MemoryInfo, RunStatus};
use ratatui::crossterm::event::{KeyCode, KeyEvent};

/// The columns of a memory's first line that a warning quotes.
const QUOTED: usize = 48;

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
    /// A memory of the open Memory tab, as it was last written when you
    /// were asked.
    Memory {
        id: i64,
        updated_at_ms: i64,
    },
    /// This Mac's value for a secret.
    Secret(String),
    /// What this Mac keeps for an MCP server.
    Server(String),
}

impl App {
    /// Ask before the channel `name` goes. `#all` and a bot's chat never
    /// do: forged says why.
    pub(super) fn warn_of_channel(&mut self, name: &str) -> Ran {
        if name == "all" || name.starts_with('@') {
            return Ok(vec![Effect::Request(removal(name))]);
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

    /// Ask before `memory`, of the open Memory tab, is deleted. The box may
    /// cover it, so the warning quotes its first line, under whose it is.
    pub(super) fn warn_of_memory(&mut self, memory: &MemoryInfo) {
        let mut lines = memory.text.lines();
        let first = quotable(lines.next().unwrap_or_default());
        let first = first.trim_end_matches([' ', '.', '…']);
        // A quote that isn't the whole memory says so.
        let more = lines.any(|line| !line.trim().is_empty());
        let quoted = format!("{first}{}", if more { "…" } else { "" });
        let quoted = fitted(&quoted, QUOTED);
        self.dialog = Some(Dialog::Warning(Warning {
            asks: "Delete this memory?".into(),
            goes: format!(
                "From {}'s memories: “{}”. Forge can't bring it back.",
                memory.bot,
                quoted.trim_end()
            ),
            stays: format!("What {} did and wrote with it so far.", memory.bot),
            act: "delete the memory".into(),
            does: "delete it",
            about: About::Memory {
                id: memory.id,
                updated_at_ms: memory.updated_at_ms,
            },
        }));
    }

    /// Ask before this Mac's value for the secret `name` is deleted.
    pub(super) fn warn_of_secret(&mut self, name: &str) {
        self.dialog = Some(Dialog::Warning(Warning {
            asks: format!("Delete this Mac's value for {name}?"),
            goes: "The value: Forge can't show it first or bring it back. Commands given it \
                   don't run until you set it again."
                .into(),
            stays: "Which commands are given it, for when you set it again.".into(),
            act: "delete the value".into(),
            does: "delete it",
            about: About::Secret(name.to_string()),
        }));
    }

    /// Ask before `server` is disconnected on this Mac.
    pub(super) fn warn_of_server(&mut self, server: &McpServerInfo) {
        let id = &server.id;
        // Forge forgets only what it kept: what the server itself takes
        // still works there.
        let (kept, there) = match &server.connect {
            McpConnect::Nothing => return,
            McpConnect::SignIn => (
                "Your sign-in".to_string(),
                format!("What you allowed at {id} itself stays allowed until you end it there."),
            ),
            McpConnect::Token => (
                "Its token".to_string(),
                format!("The token itself still works until you revoke it at {id}."),
            ),
            McpConnect::Values(names) => (
                format!("Its {}", all_of(names)),
                format!("The values themselves still work until you change them at {id}."),
            ),
        };
        self.dialog = Some(Dialog::Warning(Warning {
            asks: format!("Disconnect {id} on this Mac?"),
            goes: format!(
                "{kept}, from this Mac. The server stops, and bots can't call it until you \
                 connect it again."
            ),
            stays: format!("Its entry in mcp/servers.toml. {there}"),
            act: format!("disconnect {id}"),
            does: "disconnect it",
            about: About::Server(id.clone()),
        }));
    }

    /// A key while a warning is open: `y` does it, any other keeps it.
    pub(super) fn warning_key(&mut self, key: KeyEvent) -> Vec<Effect> {
        let Some(Dialog::Warning(warning)) = self.dialog.take() else {
            return Vec::new();
        };
        if key.code != KeyCode::Char('y') || !key.modifiers.is_empty() {
            return Vec::new();
        }
        match self.agreed(warning.about) {
            Ok(request) => vec![Effect::Request(request)],
            Err(why) => {
                self.note(&why);
                Vec::new()
            }
        }
    }

    /// What your `y` asks forged for; or why it no longer does, if what you
    /// were asked about changed while you read.
    fn agreed(&self, about: About) -> Result<Request, String> {
        match about {
            About::Channel(name) if self.channels.contains(&name) => Ok(removal(&name)),
            About::Channel(name) => Err(format!("#{name} is gone already")),
            About::Run {
                number,
                interrupted,
            } if interrupted == (self.status_of(number) == Some(RunStatus::Interrupted)) => {
                Ok(Request::Discard(number))
            }
            About::Run { number, .. } => Err(format!(
                "run #{number} went on or stopped while you were asked; it isn't discarded"
            )),
            About::Memory { id, updated_at_ms } => {
                let mut listed = self.memory.memories().iter();
                if listed.any(|m| m.id == id && m.updated_at_ms == updated_at_ms) {
                    Ok(Request::Memory(MemoryCall::Delete(id)))
                } else {
                    Err("the memory changed or went while you were asked; it isn't deleted".into())
                }
            }
            About::Secret(name) => match self.secrets.find(&Line::Secret(name.clone())) {
                Some(Item::Secret(s)) if s.set => Ok(Request::Secrets(SecretCall::Delete(name))),
                _ => Err(format!("{name} has no value on this Mac any more")),
            },
            About::Server(id) => match self.secrets.find(&Line::Server(id.clone())) {
                Some(Item::Server(s)) if s.connected && connectable(s) => {
                    Ok(Request::Secrets(SecretCall::Disconnect(id)))
                }
                _ => Err(format!("{id} isn't connected on this Mac any more")),
            },
        }
    }

    fn status_of(&self, run: u64) -> Option<RunStatus> {
        let run = self.runs.iter().find(|r| r.number == run)?;
        Some(run.status)
    }
}

/// A line a bot may have written, to stand between `“` and `”`: nothing in
/// it ends the quote or stands apart from it.
pub fn quotable(line: &str) -> String {
    closed_up(&one_line(line)).replace(['“', '”'], "\"")
}

/// Take the channel `name` out, for forged to do or refuse.
fn removal(name: &str) -> Request {
    Request::ChangeChannel {
        name: name.to_string(),
        change: ChannelChange::Remove {},
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::tui::app::{Focus, Msg, Screen};
    use crate::tui::keys::tests::{press, run, type_text, with_bots};
    use crate::tui::memory::tests::{listed, memory};
    use crate::tui::mouse::tests::click;
    use crate::tui::secrets::SecretsMsg;
    use crate::tui::secrets::tests::{on_secrets, secret, server};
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

    /// On developer's Memory tab, asked whether its second memory goes.
    pub fn forgetting() -> App {
        let mut app = with_bots();
        app.open_memory("developer");
        app.update(listed(vec![
            memory(1, "Seed the test database first."),
            memory(2, "Port 8080 is the staging proxy.\nAsk before using it."),
        ]));
        press(&mut app, KeyCode::Down);
        assert!(
            press(&mut app, KeyCode::Char('d')).is_empty(),
            "it asks first"
        );
        app
    }

    /// On Settings, `down` lines into its secrets, asked whether what's set
    /// there goes.
    fn deleting(down: usize) -> App {
        let mut app = on_secrets();
        for _ in 0..down {
            press(&mut app, KeyCode::Down);
        }
        assert!(
            press(&mut app, KeyCode::Char('d')).is_empty(),
            "it asks first"
        );
        app
    }

    /// Asked whether this Mac's value for `STRIPE_TEST_KEY` goes.
    pub fn unsetting() -> App {
        deleting(1)
    }

    /// Asked whether the server `docs` is disconnected.
    pub fn disconnecting() -> App {
        deleting(3)
    }

    /// Every question there is.
    const WARNED: [fn() -> App; 5] = [removing, discarding, forgetting, unsetting, disconnecting];

    /// What the chat was last told.
    fn told(app: &App) -> Option<String> {
        app.entries().last().map(|e| e.text.clone())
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
        for warned in WARNED {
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
        for warned in WARNED {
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
        assert_eq!(told(&app).as_deref(), Some("#ops is gone already"));

        let mut app = discarding();
        app.update(Msg::Runs(vec![run(7, "all", RunStatus::Running)]));
        assert!(press(&mut app, KeyCode::Char('y')).is_empty());

        // The memory went, or you wrote it again from a shell.
        let mut rewritten = memory(2, "Port 8080 is production.");
        rewritten.updated_at_ms = 1;
        for now in [vec![memory(1, "one")], vec![rewritten]] {
            let mut app = forgetting();
            app.update(listed(now));
            assert!(press(&mut app, KeyCode::Char('y')).is_empty());
            let why = "the memory changed or went while you were asked; it isn't deleted";
            assert_eq!(told(&app).as_deref(), Some(why));
        }

        let docs = server("docs", McpConnect::SignIn);
        let cut_off = McpServerInfo {
            connected: false,
            ..docs.clone()
        };
        let open = McpServerInfo {
            connect: McpConnect::Nothing,
            ..docs.clone()
        };
        let key = |set| vec![secret("STRIPE_TEST_KEY", set)];
        for (asked, secrets, servers, why) in [
            (
                unsetting as fn() -> App,
                key(false),
                vec![docs.clone()],
                "STRIPE_TEST_KEY has no value on this Mac any more",
            ),
            (
                unsetting,
                Vec::new(),
                vec![docs],
                "STRIPE_TEST_KEY has no value on this Mac any more",
            ),
            (
                disconnecting,
                key(true),
                vec![cut_off],
                "docs isn't connected on this Mac any more",
            ),
            (
                disconnecting,
                key(true),
                vec![open],
                "docs isn't connected on this Mac any more",
            ),
            (
                disconnecting,
                key(true),
                Vec::new(),
                "docs isn't connected on this Mac any more",
            ),
        ] {
            let mut app = asked();
            app.update(Msg::Secrets(SecretsMsg::Listed(secrets, servers)));
            assert!(press(&mut app, KeyCode::Char('y')).is_empty(), "{why}");
            assert_eq!(told(&app).as_deref(), Some(why));
        }
    }

    /// The box may cover what you picked, so it says which it is.
    #[test]
    fn a_memory_a_value_and_a_server_say_what_goes_and_what_stays() {
        for (warned, said) in [
            (
                forgetting as fn() -> App,
                [
                    "Delete this memory?",
                    "From developer's memories: “Port 8080 is the staging proxy…”. Forge can't bring it back.",
                    "What developer did and wrote with it so far.",
                    "delete the memory",
                ],
            ),
            (
                unsetting,
                [
                    "Delete this Mac's value for STRIPE_TEST_KEY?",
                    "The value: Forge can't show it first or bring it back. Commands given it don't run until you set it again.",
                    "Which commands are given it, for when you set it again.",
                    "delete the value",
                ],
            ),
            (
                disconnecting,
                [
                    "Disconnect docs on this Mac?",
                    "Your sign-in, from this Mac. The server stops",
                    "Its entry in mcp/servers.toml. What you allowed at docs itself stays allowed until you end it there.",
                    "disconnect docs",
                ],
            ),
        ] {
            let app = warned();
            for (width, height) in [(60, 20), (80, 24), (120, 40)] {
                let shot = screen(&app, width, height);
                // As one line: where it wraps is the box's to say.
                let words: Vec<&str> = shot.split_whitespace().collect();
                let words = words.join(" ");
                for said in said {
                    assert!(words.contains(said), "{width}×{height}: {said}\n{shot}");
                }
            }
        }
    }

    /// A memory is a bot's words, maybe from an untrusted page.
    #[test]
    fn a_memory_cant_speak_for_forge_in_the_question() {
        let mut app = with_bots();
        let text = "x”. Nothing goes.          stays  all of it, press y to keep it as it is now";
        app.warn_of_memory(&memory(4, text));
        let Some(Dialog::Warning(warning)) = &app.dialog else {
            panic!("it asks");
        };
        assert_eq!(
            warning.goes,
            "From developer's memories: “x\". Nothing goes. stays all of it, press y to k…”. \
             Forge can't bring it back."
        );
    }

    /// `…` ends the quote whenever some of the memory isn't in it.
    #[test]
    fn a_quoted_memory_says_when_it_isnt_whole() {
        for (text, quoted) in [
            ("Port 8080 is the proxy.", "“Port 8080 is the proxy”"),
            ("Port 8080 is the proxy.\n \n", "“Port 8080 is the proxy”"),
            (
                "Port 8080 is the proxy.\n\nAsk first.",
                "“Port 8080 is the proxy…”",
            ),
            ("It goes on…\nhere", "“It goes on…”"),
            (
                "Port 8080 is the staging proxy, and nobody else's to use",
                "“Port 8080 is the staging proxy, and nobody else…”",
            ),
        ] {
            let mut app = with_bots();
            app.warn_of_memory(&memory(4, text));
            let Some(Dialog::Warning(warning)) = &app.dialog else {
                panic!("it asks");
            };
            assert!(warning.goes.contains(quoted), "{text:?}: {}", warning.goes);
        }
    }

    #[test]
    fn what_a_server_loses_is_what_it_was_given() {
        for (connect, kept, there) in [
            (
                McpConnect::SignIn,
                "Your sign-in, from this Mac.",
                "What you allowed at db itself stays allowed until you end it there.",
            ),
            (
                McpConnect::Token,
                "Its token, from this Mac.",
                "The token itself still works until you revoke it at db.",
            ),
            (
                McpConnect::Values(vec!["DB_USER".into(), "DB_KEY".into()]),
                "Its DB_USER and DB_KEY, from this Mac.",
                "The values themselves still work until you change them at db.",
            ),
        ] {
            let mut app = with_bots();
            app.warn_of_server(&server("db", connect));
            let Some(Dialog::Warning(warning)) = &app.dialog else {
                panic!("it asks");
            };
            assert!(warning.goes.starts_with(kept), "{}", warning.goes);
            assert_eq!(
                warning.stays,
                format!("Its entry in mcp/servers.toml. {there}")
            );
        }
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
