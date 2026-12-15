//! What each key does, by screen and focus (spec §17.3).
//!
//! The footer shows exactly the keys handled here, from [`hints`].

pub(crate) mod asks;
mod board;
mod runs;

use super::app::{App, ComposerMode, Effect, Focus, Request, RunsTab, Screen};
use forge_proto::{Ask, AskTarget, RunStatus};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::borrow::Cow;

impl App {
    pub fn key(&mut self, key: KeyEvent) -> Vec<Effect> {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        // Keys that work everywhere.
        match key.code {
            KeyCode::Char('c') if ctrl => return self.stop_run(),
            KeyCode::Char('j') if ctrl => return self.step_channel(1),
            KeyCode::Char('k') if ctrl => return self.step_channel(-1),
            KeyCode::PageUp => {
                self.scroll += 10;
                return Vec::new();
            }
            KeyCode::PageDown => {
                self.scroll = self.scroll.saturating_sub(10);
                return Vec::new();
            }
            _ => {}
        }
        if self.pending_g {
            self.pending_g = false;
            return self.go(key.code);
        }
        if let ComposerMode::AskEdit(id) = self.composer_mode() {
            return self.editing_key(key, id);
        }
        if let Some(id) = self.live_card() {
            return self.card_key(key, id);
        }
        match (self.screen, self.focus) {
            (Screen::Chat, Focus::Typing) => self.typing(key),
            (Screen::Chat, Focus::Browsing) => self.browsing(key),
            (Screen::Board, _) => self.board_key(key),
            (Screen::Runs, _) => self.runs_key(key),
        }
    }

    fn typing(&mut self, key: KeyEvent) -> Vec<Effect> {
        match key.code {
            KeyCode::Esc if self.composer_mode() == ComposerMode::Confirm => {
                self.composer.unconfirm();
            }
            KeyCode::Esc => self.focus = Focus::Browsing,
            KeyCode::Enter => return self.submit(),
            KeyCode::Backspace => self.composer.pop(),
            KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.composer.clear();
            }
            KeyCode::Char('!') if self.composer.is_empty() => return self.shell_here(),
            KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.composer.push(c);
            }
            _ => {}
        }
        Vec::new()
    }

    fn browsing(&mut self, key: KeyEvent) -> Vec<Effect> {
        let rows = self.sidebar_rows();
        match key.code {
            KeyCode::Char('q') => return vec![Effect::Quit],
            KeyCode::Char('g') => self.pending_g = true,
            KeyCode::Char('j') | KeyCode::Down => {
                self.sidebar = (self.sidebar + 1).min(rows.len().saturating_sub(1));
            }
            KeyCode::Char('k') | KeyCode::Up => self.sidebar = self.sidebar.saturating_sub(1),
            KeyCode::Enter => {
                if let Some(row) = rows.get(self.sidebar).cloned() {
                    self.focus = Focus::Typing;
                    return self.open(&row);
                }
            }
            KeyCode::Char('i' | 'a') => self.focus = Focus::Typing,
            KeyCode::Char('@') => {
                self.focus = Focus::Typing;
                self.composer.push('@');
            }
            KeyCode::Char('/') => {
                self.focus = Focus::Typing;
                self.composer.push('/');
            }
            KeyCode::Char('r') => return self.resume_here(),
            KeyCode::Char('!') => return self.shell_here(),
            KeyCode::Char('s') => return self.share_here(),
            _ => {}
        }
        Vec::new()
    }

    /// Open the shell prompt (spec §6.5). In a bot's chat the bot sees what
    /// you run; anywhere else it goes to `#all`, hidden from bots.
    fn shell_here(&mut self) -> Vec<Effect> {
        self.screen = Screen::Chat;
        self.focus = Focus::Typing;
        if matches!(
            self.composer_mode(),
            ComposerMode::Message | ComposerMode::Confirm
        ) {
            self.note("the composer holds a draft; ^u clears it");
            return Vec::new();
        }
        let effects = self.open_shell_channel();
        self.composer = "!".into();
        effects
    }

    /// Where a shell command is recorded (spec §6.5): a bot's chat, where
    /// the bot sees it, or else `#all`, hidden from bots; opened if it
    /// isn't open.
    fn open_shell_channel(&mut self) -> Vec<Effect> {
        if self.current.starts_with('@') || self.current == "all" {
            Vec::new()
        } else {
            self.open("all")
        }
    }

    /// Share the newest output here that bots can't see yet.
    fn share_here(&mut self) -> Vec<Effect> {
        let hidden = self.entries().iter().rev().find(|e| e.hidden);
        if let Some(id) = hidden.and_then(|e| e.id.clone()) {
            return vec![Effect::Request(Request::Share(id))];
        }
        self.note("nothing here is hidden from bots");
        Vec::new()
    }

    /// `g` then a letter: c chat, b board, r runs.
    fn go(&mut self, code: KeyCode) -> Vec<Effect> {
        match code {
            KeyCode::Char('c') => self.screen = Screen::Chat,
            KeyCode::Char('b') => {
                self.screen = Screen::Board;
                return super::app::board(self.board.visit());
            }
            KeyCode::Char('r') => {
                self.screen = Screen::Runs;
                return vec![Effect::Request(Request::LoadRuns)];
            }
            _ => {}
        }
        Vec::new()
    }

    /// Enter in the composer: a command, a confirm, or a message.
    fn submit(&mut self) -> Vec<Effect> {
        let text = self.composer.text().trim().to_string();
        if text.is_empty() {
            return Vec::new();
        }
        if self.composer_mode() == ComposerMode::Shell {
            let command = text.trim_start_matches('!').trim().to_string();
            if command.is_empty() {
                return Vec::new();
            }
            self.composer.clear();
            let mut effects = self.open_shell_channel();
            effects.push(Effect::Shell {
                channel: self.current.clone(),
                command,
            });
            return effects;
        }
        if let Some(command) = text.strip_prefix('/') {
            self.composer.clear();
            return self.command(command);
        }
        if self.composer_mode() == ComposerMode::Confirm || !text.contains('@') {
            return self.send();
        }
        // It may @mention bots: let the daemon say which runs it starts.
        vec![Effect::Request(Request::Preview {
            channel: self.current.clone(),
            text,
        })]
    }

    fn command(&mut self, command: &str) -> Vec<Effect> {
        let mut words = command.split_whitespace();
        let number =
            |w: Option<&str>| w.and_then(|n| n.trim_start_matches('#').parse::<u64>().ok());
        match words.next() {
            Some("quit" | "q") => vec![Effect::Quit],
            Some("doctor") => vec![Effect::Request(Request::Doctor)],
            Some("runs") => {
                self.screen = Screen::Runs;
                vec![Effect::Request(Request::LoadRuns)]
            }
            Some("asks") => {
                // Bring back the asks you put off, and any answer still
                // without a reply (forged refuses a second answer).
                self.later.clear();
                self.answering.clear();
                if self.asks.is_empty() {
                    self.note("nothing waits on you");
                }
                vec![Effect::Request(Request::LoadAsks)]
            }
            Some("git") => match (words.next(), number(words.next())) {
                (Some("restore"), Some(n)) => vec![Effect::Request(Request::GitRestore(n))],
                (Some("restore") | None, None) => vec![Effect::Request(Request::GitSnapshots)],
                _ => {
                    self.note("usage: /git restore <snapshot number> · /git lists them");
                    Vec::new()
                }
            },
            Some(verb @ ("resume" | "cancel" | "discard")) => {
                let Some(n) = number(words.next()) else {
                    self.note(&format!("usage: /{verb} <run number>"));
                    return Vec::new();
                };
                vec![match verb {
                    "resume" => Effect::Request(Request::Resume(n)),
                    "cancel" => Effect::Request(Request::Cancel(n)),
                    _ => Effect::Request(Request::Discard(n)),
                }]
            }
            _ => {
                self.note(
                    "/doctor · /runs · /asks · /git restore <n> · /resume <n> · /cancel <n> · \
                     /discard <n> · /quit · @bot asks a bot",
                );
                Vec::new()
            }
        }
    }

    /// ^c: stop the selected run on the runs screen, else the newest live run here.
    fn stop_run(&mut self) -> Vec<Effect> {
        let run = match self.screen {
            Screen::Runs => self.runs.get(self.run_cursor),
            Screen::Board => {
                let live = self.board.live_run();
                return live
                    .map(|n| Effect::Request(Request::Cancel(n)))
                    .into_iter()
                    .collect();
            }
            Screen::Chat => self
                .runs
                .iter()
                .find(|r| r.channel == self.current && r.status.is_active()),
        };
        run.map(|r| Effect::Request(Request::Cancel(r.number)))
            .into_iter()
            .collect()
    }

    /// `r` in chat: resume the newest interrupted run in this channel.
    fn resume_here(&mut self) -> Vec<Effect> {
        let run = self
            .runs
            .iter()
            .find(|r| r.channel == self.current && r.status == RunStatus::Interrupted);
        if let Some(r) = run {
            return vec![Effect::Request(Request::Resume(r.number))];
        }
        self.note("nothing to resume here");
        Vec::new()
    }

    fn step_channel(&mut self, by: isize) -> Vec<Effect> {
        let rows = self.sidebar_rows();
        let Some(here) = rows.iter().position(|r| *r == self.current) else {
            return Vec::new();
        };
        let len = isize::try_from(rows.len()).unwrap_or(1);
        let here = isize::try_from(here).unwrap_or(0);
        let next = usize::try_from((here + by).rem_euclid(len)).unwrap_or(0);
        self.sidebar = next;
        self.screen = Screen::Chat;
        self.open(&rows[next])
    }
}

/// The keys of a permission ask's card: the answers that keep a rule only
/// if a rule can be kept, editing only for a command.
fn permission_hints(ask: &Ask) -> Vec<Hint> {
    let Ask::Permission(p) = ask else {
        return Vec::new();
    };
    let mut keys: Vec<(&str, &str)> = if p.keepable() {
        vec![("1–4", "allow"), ("y", "allow for this run")]
    } else {
        vec![("1", "allow once")]
    };
    keys.push(("n", "deny"));
    if matches!(p.target, AskTarget::Command { .. }) {
        keys.push(("e", "edit command"));
    }
    keys.push(("esc", "later"));
    keys.into_iter()
        .map(|(k, l)| (k.into(), l.into()))
        .collect()
}

/// Keys the composer's placeholder names too: the first hints a narrow
/// footer leaves out, so the keys said nowhere else stay.
pub const SAID_BY_COMPOSER: [&str; 3] = ["@", "/", "!"];

/// A key and what it does, as the footer shows them.
pub type Hint = (Cow<'static, str>, Cow<'static, str>);

/// The keys valid right now, for the footer.
pub fn hints(app: &App) -> Vec<Hint> {
    let fixed = |pairs: &[(&'static str, &'static str)]| -> Vec<Hint> {
        pairs
            .iter()
            .map(|(k, l)| ((*k).into(), (*l).into()))
            .collect()
    };
    let mode = app.composer_mode();
    if let ComposerMode::AskEdit(_) = mode {
        return fixed(&[("⏎", "keep edit"), ("esc", "drop edit")]);
    }
    if let Some(card) = app.card() {
        if let Some((yes, no)) = forge::asks::yes_no(&card.ask) {
            return fixed(&[("y", yes), ("n", no), ("esc", "later")]);
        }
        return permission_hints(&card.ask);
    }
    fixed(match (app.screen, app.focus, mode) {
        (Screen::Chat, Focus::Typing, ComposerMode::Shell) => &[
            ("⏎", "run in your shell"),
            ("esc", "browse"),
            ("^u", "clear"),
        ],
        (Screen::Chat, Focus::Typing, ComposerMode::Confirm) => &[("⏎", "start"), ("esc", "edit")],
        (Screen::Chat, Focus::Typing, _) => &[
            ("⏎", "send"),
            ("@", "ask a bot"),
            ("/", "commands"),
            ("!", "shell"),
            ("^j/^k", "channel"),
            ("^c", "stop run"),
            ("esc", "browse"),
        ],
        (Screen::Chat, Focus::Browsing, _) => &[
            ("j/k", "move"),
            ("⏎", "open"),
            ("i", "write"),
            ("@", "ask a bot"),
            ("!", "shell"),
            ("s", "share"),
            ("r", "resume"),
            ("g b", "board"),
            ("g r", "runs"),
            ("q", "quit"),
        ],
        (Screen::Board, _, _) => return board::hints(app),
        (Screen::Runs, _, _) if app.runs_tab == RunsTab::Log => {
            if app.log.typing.is_some() {
                &[("⏎", "search"), ("esc", "cancel")]
            } else if app.log.search.is_empty() {
                &[
                    ("j/k", "move"),
                    ("f", "find"),
                    ("tab", "runs"),
                    ("!", "shell"),
                    ("esc", "chat"),
                    ("q", "quit"),
                ]
            } else {
                &[
                    ("j/k", "move"),
                    ("f", "find"),
                    ("esc", "clear search"),
                    ("tab", "runs"),
                    ("q", "quit"),
                ]
            }
        }
        (Screen::Runs, _, _) => &[
            ("j/k", "run"),
            ("r", "resume"),
            ("d", "discard"),
            ("^c", "stop"),
            ("tab", "log"),
            ("!", "shell"),
            ("esc", "chat"),
            ("q", "quit"),
        ],
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::tui::app::Msg;
    use forge_proto::{BotInfo, BotStatus, PlannedRun, PostPreview, RunSummary};

    /// The footer's hints on one line, `key label · key label`.
    pub(crate) fn hint_line(app: &App) -> String {
        let pairs: Vec<String> = hints(app).iter().map(|(k, l)| format!("{k} {l}")).collect();
        pairs.join(" · ")
    }

    pub(crate) fn press(app: &mut App, code: KeyCode) -> Vec<Effect> {
        app.key(KeyEvent::new(code, KeyModifiers::NONE))
    }

    pub(crate) fn ctrl(app: &mut App, c: char) -> Vec<Effect> {
        app.key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL))
    }

    pub(crate) fn type_text(app: &mut App, text: &str) {
        for c in text.chars() {
            press(app, KeyCode::Char(c));
        }
    }

    pub(crate) fn with_bots() -> App {
        let mut app = App::default();
        let bots = ["product-owner", "developer"]
            .iter()
            .map(|id| BotInfo {
                id: (*id).into(),
                name: (*id).into(),
                description: String::new(),
                avatar: String::new(),
                status: BotStatus::Idle,
                run: None,
            })
            .collect();
        app.update(Msg::Bots(bots));
        app
    }

    pub(crate) fn run(number: u64, channel: &str, status: RunStatus) -> RunSummary {
        RunSummary {
            number,
            id: format!("r{number}"),
            bot: "developer".into(),
            channel: channel.into(),
            status,
            wait_reason: None,
            authorization: "you_confirmed".into(),
            mode: "interactive".into(),
            created_at_ms: 0,
            updated_at_ms: 0,
            error: None,
            tokens_in: 0,
            tokens_out: 0,
            project: None,
            card: None,
        }
    }

    pub(crate) fn planned(bot: &str) -> PlannedRun {
        PlannedRun {
            bot: bot.into(),
            model: Some("sonnet".into()),
        }
    }

    #[test]
    fn a_mention_is_previewed_then_needs_a_second_enter() {
        let mut app = with_bots();
        type_text(&mut app, "@developer fix it");
        let asked = press(&mut app, KeyCode::Enter);
        assert_eq!(
            asked,
            [Effect::Request(Request::Preview {
                channel: "all".into(),
                text: "@developer fix it".into()
            })]
        );
        app.update(Msg::Preview {
            text: "@developer fix it".into(),
            preview: PostPreview {
                mentioned: true,
                runs: vec![planned("developer")],
                unknown_mentions: Vec::new(),
            },
        });
        assert_eq!(app.composer.runs(), Some(&[planned("developer")][..]));
        assert_eq!(
            press(&mut app, KeyCode::Enter),
            [Effect::Request(Request::Post {
                channel: "all".into(),
                text: "@developer fix it".into()
            })]
        );
        assert!(app.composer.is_empty() && app.composer.runs().is_none());
    }

    #[test]
    fn esc_cancels_the_confirm_and_then_leaves_typing() {
        let mut app = with_bots();
        type_text(&mut app, "@developer x");
        app.composer.confirm(vec![planned("developer")]);
        press(&mut app, KeyCode::Esc);
        assert!(app.composer.runs().is_none());
        assert_eq!(app.focus, Focus::Typing);
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.focus, Focus::Browsing);
    }

    #[test]
    fn plain_text_sends_at_once_and_unmatched_mentions_after_the_preview() {
        let mut app = with_bots();
        type_text(&mut app, "what next?");
        assert!(matches!(
            press(&mut app, KeyCode::Enter)[..],
            [Effect::Request(Request::Post { .. })]
        ));

        type_text(&mut app, "cc @nobody");
        press(&mut app, KeyCode::Enter);
        let sent = app.update(Msg::Preview {
            text: "cc @nobody".into(),
            preview: PostPreview {
                mentioned: true,
                runs: Vec::new(),
                unknown_mentions: vec!["nobody".into()],
            },
        });
        assert!(matches!(sent[..], [Effect::Request(Request::Post { .. })]));
    }

    #[test]
    fn a_stale_preview_is_ignored() {
        let mut app = with_bots();
        type_text(&mut app, "@developer a");
        press(&mut app, KeyCode::Enter);
        type_text(&mut app, "b");
        let effects = app.update(Msg::Preview {
            text: "@developer a".into(),
            preview: PostPreview {
                mentioned: true,
                runs: vec![planned("developer")],
                unknown_mentions: Vec::new(),
            },
        });
        assert!(effects.is_empty() && app.composer.runs().is_none());
    }

    #[test]
    fn slash_commands_run_locally() {
        let mut app = App::default();
        type_text(&mut app, "/doctor");
        assert_eq!(
            press(&mut app, KeyCode::Enter),
            [Effect::Request(Request::Doctor)]
        );
        type_text(&mut app, "/resume #7");
        assert_eq!(
            press(&mut app, KeyCode::Enter),
            [Effect::Request(Request::Resume(7))]
        );
        type_text(&mut app, "/git restore 4");
        assert_eq!(
            press(&mut app, KeyCode::Enter),
            [Effect::Request(Request::GitRestore(4))]
        );
        type_text(&mut app, "/git");
        assert_eq!(
            press(&mut app, KeyCode::Enter),
            [Effect::Request(Request::GitSnapshots)]
        );
        type_text(&mut app, "/runs");
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.screen, Screen::Runs);
    }

    #[test]
    fn r_resumes_the_interrupted_run_in_this_channel() {
        let mut app = App::default();
        app.update(Msg::Runs(vec![
            run(3, "@developer", RunStatus::Interrupted),
            run(2, "all", RunStatus::Interrupted),
        ]));
        press(&mut app, KeyCode::Esc);
        assert_eq!(
            press(&mut app, KeyCode::Char('r')),
            [Effect::Request(Request::Resume(2))]
        );
    }

    #[test]
    fn ctrl_c_stops_the_live_run_here() {
        let mut app = App::default();
        app.update(Msg::Runs(vec![run(4, "all", RunStatus::Running)]));
        assert_eq!(ctrl(&mut app, 'c'), [Effect::Request(Request::Cancel(4))]);
    }

    #[test]
    fn ctrl_j_walks_channels_then_bot_chats() {
        let mut app = with_bots();
        assert_eq!(
            ctrl(&mut app, 'j'),
            [Effect::Request(Request::LoadHistory(
                "@product-owner".into()
            ))]
        );
        ctrl(&mut app, 'j');
        assert_eq!(app.current, "@developer");
        ctrl(&mut app, 'j');
        assert_eq!(app.current, "all", "wraps around");
    }

    #[test]
    fn g_r_opens_runs_and_q_quits_only_while_browsing() {
        let mut app = App::default();
        type_text(&mut app, "q");
        assert_eq!(app.composer.text(), "q", "q is text while typing");
        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Char('g'));
        assert_eq!(
            press(&mut app, KeyCode::Char('r')),
            [Effect::Request(Request::LoadRuns)]
        );
        assert_eq!(app.screen, Screen::Runs);
        assert_eq!(press(&mut app, KeyCode::Char('q')), [Effect::Quit]);
    }

    #[test]
    fn bang_opens_the_shell_in_all_unless_in_a_bot_chat() {
        let mut app = with_bots();
        app.open("general");
        app.focus = Focus::Browsing;
        press(&mut app, KeyCode::Char('!'));
        assert_eq!((app.current.as_str(), app.composer.text()), ("all", "!"));
        assert_eq!(app.focus, Focus::Typing);
        type_text(&mut app, "cargo test");
        assert_eq!(
            press(&mut app, KeyCode::Enter),
            [Effect::Shell {
                channel: "all".into(),
                command: "cargo test".into()
            }]
        );
        assert!(app.composer.is_empty());

        app.open("@developer");
        type_text(&mut app, "!ls");
        assert_eq!(app.current, "@developer", "a bot's chat keeps it");
        assert_eq!(
            press(&mut app, KeyCode::Enter),
            [Effect::Shell {
                channel: "@developer".into(),
                command: "ls".into()
            }]
        );
        type_text(&mut app, "!  ");
        assert!(press(&mut app, KeyCode::Enter).is_empty(), "nothing to run");
    }

    #[test]
    fn a_shell_command_after_spaces_is_one_too() {
        let mut app = with_bots();
        app.open("general");
        type_text(&mut app, " !ls");
        assert_eq!(app.composer_mode(), ComposerMode::Shell, "its hints too");
        let effects = press(&mut app, KeyCode::Enter);
        assert_eq!(
            effects.last(),
            Some(&Effect::Shell {
                channel: "all".into(),
                command: "ls".into()
            }),
            "recorded in #all, hidden from bots, as `!` there would be"
        );
        assert_eq!(app.current, "all");
        assert!(app.composer.is_empty());
    }

    #[test]
    fn bang_never_drops_a_draft() {
        let mut app = with_bots();
        type_text(&mut app, "half a thought");
        app.focus = Focus::Browsing;
        press(&mut app, KeyCode::Char('!'));
        assert_eq!(app.composer.text(), "half a thought");
        type_text(&mut app, "!");
        assert_eq!(
            app.composer.text(),
            "half a thought!",
            "typed mid-draft it's text"
        );
    }

    #[test]
    fn s_shares_the_newest_hidden_output() {
        let mut app = with_bots();
        app.focus = Focus::Browsing;
        press(&mut app, KeyCode::Char('s'));
        assert_eq!(
            app.entries().last().unwrap().text,
            "nothing here is hidden from bots"
        );

        let mut shot = crate::tui::app::tests::message(1, "all", "you", "shell", "$ ls");
        shot.visibility = forge_proto::Visibility::Humans;
        app.update(crate::tui::app::tests::posted(1, &shot));
        assert!(app.entries().last().unwrap().hidden);
        assert_eq!(
            press(&mut app, KeyCode::Char('s')),
            [Effect::Request(Request::Share("m1".into()))]
        );
        shot.visibility = forge_proto::Visibility::All;
        app.update(Msg::Event(forge_proto::EventRecord {
            kind: "message.shared".into(),
            ..match crate::tui::app::tests::posted(2, &shot) {
                Msg::Event(e) => e,
                _ => unreachable!(),
            }
        }));
        assert!(!app.entries().last().unwrap().hidden, "shared");
    }
}
