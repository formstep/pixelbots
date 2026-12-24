//! What each key does, by the mode the keys are in (spec §17.3): see
//! [`mode::KeyMode`], which the footer's [`hints`] match on too.

pub(crate) mod asks;
pub(super) mod board;
mod hints;
pub(super) mod mode;
mod nav;
pub(crate) mod palette;
mod runs;
mod writing;

use super::app::{App, ComposerMode, Effect, Focus, Request, Screen};
use super::commands;
use forge_proto::RunStatus;
pub(super) use mode::KeyMode;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// Whether `key` is held with ctrl or alt, so it's not the letter or the
/// `⏎` that answers something.
pub(in crate::tui) fn held(key: KeyEvent) -> bool {
    key.modifiers
        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
}

impl App {
    /// Text pasted in one go: it's text where you're writing, and never
    /// keys, which could answer an ask, delete something or run a command.
    /// A secret's value being typed takes it whole, newlines too, and so
    /// does a message; a command, an ask's edit and a screen's prompt take
    /// it on one line. Nothing is sent until you press ⏎. Anywhere else
    /// it's dropped.
    pub fn paste(&mut self, text: &str) -> Vec<Effect> {
        self.selection = None;
        if self.screen == Screen::Settings && self.secrets.entering.is_some() {
            self.secrets.pasted(&text.replace("\r\n", "\n"));
            return Vec::new();
        }
        let text = forge::text::clean(&text.replace("\r\n", "\n").replace('\r', "\n"));
        let blanked = |c: char| if c.is_whitespace() { ' ' } else { c };
        let line: String = text.chars().map(blanked).collect();
        if self.form_pasted(&line) || self.new_factory_pasted(&line) || self.launch_pasted(&line) {
            return Vec::new();
        }
        // A card or a form that hasn't settled doesn't take keys yet.
        let mode = match self.key_mode() {
            KeyMode::Card { settled: false, .. }
            | KeyMode::Install { settled: false }
            | KeyMode::Launch { settled: false } => self.focus_mode(),
            mode => mode,
        };
        let mut effects = Vec::new();
        match mode {
            KeyMode::AskEdit(_) => line.chars().for_each(|c| self.composer.push(c)),
            KeyMode::Typing(_) | KeyMode::Completing(_) => {
                for c in text.trim_end_matches('\n').chars() {
                    if c == '\n' && self.composer.new_line() {
                        continue;
                    }
                    let key = KeyEvent::new(KeyCode::Char(blanked(c)), KeyModifiers::NONE);
                    effects.extend(self.typing(key));
                }
            }
            KeyMode::Entering(Screen::Board) if self.board.prompt.is_some() => {
                if let Some(prompt) = &mut self.board.prompt {
                    prompt.paste(&line);
                }
            }
            KeyMode::Entering(Screen::Factory) if self.log.typing.is_some() => {
                if let Some(typed) = &mut self.log.typing {
                    typed.push_str(&line);
                }
            }
            _ => {
                self.note("a paste goes only where you're writing; this one was dropped");
                return effects;
            }
        }
        self.after_keys(effects)
    }

    pub fn key(&mut self, key: KeyEvent) -> Vec<Effect> {
        self.selection = None;
        self.heard_missing();
        let effects = self.handle(key);
        self.after_keys(effects)
    }

    /// What follows from keys, once they're handled.
    fn after_keys(&mut self, mut effects: Vec<Effect>) -> Vec<Effect> {
        // A pick lasts while the list shows; opened again, it starts at
        // the top.
        if self.completion().is_none() {
            self.completing.picked = None;
        }
        // A list you closed stays closed only until what you wrote changes.
        if self.completing.closed.as_deref() != Some(self.composer.text()) {
            self.completing.closed = None;
        }
        self.wrote_on();
        // What a `!` line could become is worked out off the key path.
        if let Some(line) = self.shell_line_to_complete() {
            effects.push(Effect::Complete {
                line,
                folder: self.shell_folder.clone(),
            });
        }
        effects
    }

    fn handle(&mut self, key: KeyEvent) -> Vec<Effect> {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        // What's asked over the page has every key but the one that quits.
        if self.dialog.is_some() && !(ctrl && key.code == KeyCode::Char('q')) {
            return self.key_in(self.key_mode(), key);
        }
        // Keys that work everywhere.
        match key.code {
            KeyCode::Char('c') if ctrl => return self.stop_run(),
            KeyCode::Char('q') if ctrl => return vec![Effect::Quit],
            KeyCode::Char('j') if ctrl => return self.step_channel(1),
            KeyCode::Char('k') if ctrl => return self.step_channel(-1),
            KeyCode::PageUp => return self.page(-10),
            KeyCode::PageDown => return self.page(10),
            KeyCode::End if self.end_is_newest() => {
                self.show_newest();
                return Vec::new();
            }
            _ => {}
        }
        self.key_in(self.key_mode(), key)
    }

    /// A key in `mode`.
    fn key_in(&mut self, mode: KeyMode, key: KeyEvent) -> Vec<Effect> {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        if mode.commands_and_shell() {
            match key.code {
                KeyCode::Char('/') if !ctrl => return self.start_command(),
                KeyCode::Char('!') if !ctrl => return self.shell_here(),
                _ => {}
            }
        }
        // A list's keys are plain ones: `^d`, meant to scroll, isn't `d`.
        if matches!(mode, KeyMode::Within(_)) && held(key) {
            return Vec::new();
        }
        // `v` is the same key in every list that takes letters (spec
        // §17.3), never while writing or answering.
        if let KeyMode::Within(screen) = mode
            && key.code == KeyCode::Char('v')
            && !ctrl
            && super::details::switched_by_v(screen)
        {
            self.switch_details();
            return Vec::new();
        }
        if mode.switches_prompt() && key.code == KeyCode::BackTab && self.has_prompt() {
            self.switch_prompt();
            return Vec::new();
        }
        if matches!(mode, KeyMode::Within(_) | KeyMode::Navigating(_))
            && key.code == KeyCode::Tab
            && self.has_page_prompt()
        {
            self.write_here();
            return Vec::new();
        }
        match mode {
            KeyMode::Warning => self.warning_key(key),
            KeyMode::Form => self.form_key(key),
            KeyMode::NewFactory => self.new_factory_key(key),
            KeyMode::AskEdit(id) => self.editing_key(key, id),
            KeyMode::Card { id, settled: true } => {
                let moves = matches!(
                    key.code,
                    KeyCode::Left
                        | KeyCode::Right
                        | KeyCode::Up
                        | KeyCode::Down
                        | KeyCode::Tab
                        | KeyCode::BackTab
                );
                let under = self.focus_mode();
                match key.code {
                    // Neither answers an ask, so the card doesn't hold them.
                    KeyCode::Char('/') if key.modifiers.is_empty() => self.start_command(),
                    _ if moves && matches!(under, KeyMode::Navigating(_)) => {
                        self.key_in(under, key)
                    }
                    _ => self.card_key(key, id),
                }
            }
            KeyMode::Card { settled: false, .. } => self.key_in(self.focus_mode(), key),
            KeyMode::Install { settled } => match key.code {
                KeyCode::Esc => self.drop_install(),
                KeyCode::Char('/') => self.start_command(),
                _ if settled => self.install_key(key),
                _ => self.key_in(self.focus_mode(), key),
            },
            // Its answer is yours to write, `/` and all.
            KeyMode::Launch { settled } => match key.code {
                KeyCode::Esc => self.drop_launch(),
                _ if self.launch_writing() => self.launch_key(key),
                KeyCode::Char('/') => self.start_command(),
                _ if settled => self.launch_key(key),
                _ => self.key_in(self.focus_mode(), key),
            },
            KeyMode::Completing(_) => self.palette_key(key).unwrap_or_else(|| self.typing(key)),
            KeyMode::Typing(_) => self.typing(key),
            KeyMode::Navigating(_) => self.navigating(key),
            // Each screen's list takes what it's writing or confirming
            // first.
            KeyMode::Within(screen) | KeyMode::Entering(screen) => match screen {
                Screen::Board => self.board_key(key),
                Screen::Factory => self.factory_key(key),
                Screen::Memory => self.memory_key(key),
                Screen::Settings => self.settings_key(key),
                Screen::Files => self.files_key(key),
                Screen::Waiting => self.waiting_key(key),
                // No other screen has a list to be in.
                Screen::Chat => {
                    self.step_out();
                    Vec::new()
                }
            },
        }
    }

    fn typing(&mut self, key: KeyEvent) -> Vec<Effect> {
        match key.code {
            KeyCode::Esc if self.composer_mode() == ComposerMode::Confirm => {
                self.composer.unconfirm();
            }
            // Out of the chat's composer; back to the list of a page.
            KeyCode::Esc => self.focus = self.screen.focus(Focus::Within),
            KeyCode::Enter if self.starts_a_line(key) => self.new_line(),
            KeyCode::Enter => return self.submit(),
            KeyCode::Up => self.up(),
            KeyCode::Down => self.down(),
            KeyCode::Char('!') if self.composer.is_empty() => return self.shell_here(),
            _ => self.write(key),
        }
        Vec::new()
    }

    /// Open the shell prompt (spec §6.5). In a bot's chat the bot sees what
    /// you run; anywhere else it goes to `#all`, hidden from bots.
    pub(in crate::tui) fn shell_here(&mut self) -> Vec<Effect> {
        let mut effects = self.show(Screen::Chat, Focus::Typing);
        if matches!(
            self.composer_mode(),
            ComposerMode::Message | ComposerMode::Confirm
        ) {
            self.note("the composer holds a draft; ^u clears it");
            return effects;
        }
        effects.extend(self.open_shell_channel());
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
    pub(super) fn share_here(&mut self) -> Vec<Effect> {
        let hidden = self.entries().iter().rev().find(|e| e.hidden);
        if let Some(id) = hidden.and_then(|e| e.id.clone()) {
            return vec![Effect::Request(Request::Share(id))];
        }
        self.note("nothing here is hidden from bots");
        Vec::new()
    }

    /// Enter in the composer: a command, a confirm, or a message.
    fn submit(&mut self) -> Vec<Effect> {
        let text = self.composer.text().trim().to_string();
        if text.is_empty() {
            return Vec::new();
        }
        if self.composer_mode() == ComposerMode::Shell {
            let mut effects = self.go_to_the_chat();
            let command = text.trim_start_matches('!').trim().to_string();
            if command.is_empty() {
                return effects;
            }
            // A message of several lines that `!` was put before: a line
            // you didn't mean to run may be among them.
            if command.contains('\n') {
                self.note("a `!` command is one line; this has several, and none of it ran");
                return effects;
            }
            self.composer.clear();
            effects.extend(self.open_shell_channel());
            effects.push(Effect::Shell {
                channel: self.current.clone(),
                command,
            });
            return effects;
        }
        if let Some(command) = text.strip_prefix('/') {
            self.composer.clear();
            let mut effects = self.go_to_the_chat();
            effects.extend(commands::run(self, command));
            return effects;
        }
        // A card's number and nothing else: you're going to it, not
        // telling the channel its number.
        if let Some(card) = self.card_alone(&text) {
            self.composer.clear();
            return self.open_card(card);
        }
        let message = match self.outgoing() {
            Ok(message) => message,
            Err(why) => {
                self.refuse(why);
                return Vec::new();
            }
        };
        // It may @mention bots, or the page names a card for you that a run
        // would take as its own: let the daemon say which runs it starts.
        let asks = message.text.contains('@') || message.page_card().is_some();
        if self.composer.confirming() == Some(&message) || !asks {
            return self.post(message);
        }
        // A message confirmed for another chat is asked about anew.
        self.composer.unconfirm();
        vec![Effect::Request(Request::Preview(message))]
    }

    /// The chat, where a command says what came of it, from a prompt under
    /// a page.
    pub(super) fn go_to_the_chat(&mut self) -> Vec<Effect> {
        if self.screen == Screen::Chat {
            return Vec::new();
        }
        self.show(Screen::Chat, Focus::Typing)
    }

    /// ^c: stop the run [`App::run_to_stop`] names.
    fn stop_run(&mut self) -> Vec<Effect> {
        let run = self.run_to_stop();
        run.map(|n| Effect::Request(Request::Cancel(n)))
            .into_iter()
            .collect()
    }

    /// The run ^c stops: the selected one on the factory page, the selected
    /// card's on the board, else the newest live run in the open channel.
    pub(super) fn run_to_stop(&self) -> Option<u64> {
        let run = match self.screen {
            Screen::Factory => {
                let selected = self.selected_run();
                selected.filter(|run| run.status.is_active())
            }
            Screen::Board => return self.board.live_run(),
            Screen::Chat => self
                .runs
                .iter()
                .find(|r| r.channel == self.current && r.status.is_active()),
            Screen::Waiting => match self.waiting_selected() {
                Some(crate::tui::waiting::Item::Starting(n)) => return Some(n),
                _ => None,
            },
            Screen::Files | Screen::Settings | Screen::Memory => None,
        };
        run.map(|r| r.number)
    }

    /// `/resume` without a run: resume the newest interrupted run in this channel.
    pub(super) fn resume_here(&mut self) -> Vec<Effect> {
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
}

pub(super) use hints::ASK;
pub use hints::{Goes, Hint, goes, hints};

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::tui::app::{Msg, Part};
    use crate::tui::composer::Outgoing;
    use crate::tui::factory::Item;
    use forge_proto::{BotInfo, BotStatus, ChannelInfo, PlannedRun, PostPreview, RunSummary};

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

    /// The lead and developer, in `#all`.
    pub(crate) fn with_bots() -> App {
        let mut app = App::default();
        let bots = ["lead", "developer"]
            .iter()
            .map(|id| BotInfo {
                id: (*id).into(),
                name: (*id).into(),
                description: String::new(),
                status: BotStatus::Idle,
                run: None,
                notes: 0,
            })
            .collect();
        app.update(Msg::Bots(bots));
        app.update(Msg::Channels(vec![ChannelInfo {
            name: "all".into(),
            members: Vec::new(),
            default_bot: Some("lead".into()),
            instructions: None,
        }]));
        app
    }

    /// A chat with 12 channels and 30 idle bots, more than 24 rows hold.
    pub(crate) fn crowded() -> App {
        let mut app = with_bots();
        let channel = |name: String| ChannelInfo {
            name,
            members: Vec::new(),
            default_bot: None,
            instructions: None,
        };
        let names = ["all".to_string()].into_iter();
        let channels = names.chain((1..=11).map(|n| format!("team-{n}")));
        app.update(Msg::Channels(channels.map(channel).collect()));
        let bot = |n| BotInfo {
            id: format!("bot-{n}"),
            name: format!("bot-{n}"),
            description: String::new(),
            status: BotStatus::Idle,
            run: None,
            notes: 0,
        };
        app.update(Msg::Bots((1..=30).map(bot).collect()));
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
            tainted: false,
            taint_sources: Vec::new(),
            routine: None,
            asked: None,
            said: None,
        }
    }

    /// `app` with what it would send previewed: it starts `bots`.
    pub(crate) fn confirm(app: &mut App, bots: &[&str]) {
        let message = app.outgoing().expect("a message to send");
        let runs = bots.iter().copied().map(planned).collect();
        app.composer.confirm(message, runs);
    }

    pub(crate) fn planned(bot: &str) -> PlannedRun {
        PlannedRun {
            bot: bot.into(),
            model: Some("sonnet".into()),
            card: None,
            project: None,
        }
    }

    #[test]
    fn a_mention_is_previewed_then_needs_a_second_enter() {
        let mut app = with_bots();
        type_text(&mut app, "@developer fix it");
        let fix = Outgoing::in_chat("all", "@developer fix it");
        let asked = press(&mut app, KeyCode::Enter);
        assert_eq!(asked, [Effect::Request(Request::Preview(fix.clone()))]);
        app.update(Msg::Preview {
            message: fix.clone(),
            answer: Ok(PostPreview {
                mentioned: true,
                runs: vec![planned("developer")],
                unknown_mentions: Vec::new(),
            }),
        });
        assert_eq!(app.composer.runs(), Some(&[planned("developer")][..]));
        assert_eq!(
            press(&mut app, KeyCode::Enter),
            [Effect::Request(Request::Post(fix))]
        );
        assert!(app.composer.is_empty() && app.composer.runs().is_none());
    }

    #[test]
    fn esc_cancels_the_confirm_and_then_leaves_typing() {
        let mut app = with_bots();
        type_text(&mut app, "@developer x");
        confirm(&mut app, &["developer"]);
        press(&mut app, KeyCode::Esc);
        assert!(app.composer.runs().is_none());
        assert_eq!(app.focus, Focus::Typing);
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.focus, Focus::Navigating);
    }

    #[test]
    fn plain_text_sends_at_once_and_unmatched_mentions_after_the_preview() {
        let mut app = with_bots();
        type_text(&mut app, "what next?");
        assert!(matches!(
            press(&mut app, KeyCode::Enter)[..],
            [Effect::Request(Request::Post(_))]
        ));

        type_text(&mut app, "cc @nobody");
        press(&mut app, KeyCode::Enter);
        let sent = app.update(Msg::Preview {
            message: Outgoing::in_chat("all", "cc @nobody"),
            answer: Ok(PostPreview {
                mentioned: true,
                runs: Vec::new(),
                unknown_mentions: vec!["nobody".into()],
            }),
        });
        assert!(matches!(sent[..], [Effect::Request(Request::Post(_))]));
    }

    #[test]
    fn a_stale_preview_is_ignored() {
        let changes: [fn(&mut App); 2] = [
            |app| type_text(app, "b"),
            |app| drop(app.open("@developer")),
        ];
        for change in changes {
            let mut app = with_bots();
            type_text(&mut app, "@developer a");
            press(&mut app, KeyCode::Enter);
            change(&mut app);
            let effects = app.update(Msg::Preview {
                message: Outgoing::in_chat("all", "@developer a"),
                answer: Ok(PostPreview {
                    mentioned: true,
                    runs: vec![planned("developer")],
                    unknown_mentions: Vec::new(),
                }),
            });
            assert!(effects.is_empty() && app.composer.runs().is_none());
        }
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
        assert_eq!(app.screen, Screen::Factory);
    }

    #[test]
    fn resume_without_a_run_resumes_the_interrupted_run_in_this_channel() {
        let mut app = App::default();
        app.update(Msg::Runs(vec![
            run(3, "@developer", RunStatus::Interrupted),
            run(2, "all", RunStatus::Interrupted),
        ]));
        type_text(&mut app, "/resume");
        assert_eq!(
            press(&mut app, KeyCode::Enter),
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
            [Effect::Request(Request::LoadHistory("@lead".into()))]
        );
        ctrl(&mut app, 'j');
        assert_eq!(app.current, "@developer");
        ctrl(&mut app, 'j');
        assert_eq!(app.current, "all", "wraps around");
    }

    #[test]
    fn esc_then_arrows_move_between_screens_and_between_channels_and_bots() {
        let mut app = with_bots();
        press(&mut app, KeyCode::Left);
        press(&mut app, KeyCode::Down);
        assert_eq!(
            (app.screen, app.current.as_str()),
            (Screen::Chat, "all"),
            "while you write, arrows move nothing"
        );
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.focus, Focus::Navigating);
        assert_eq!(
            hint_line(&app),
            "←/→ screens · ↑/↓ channels, bots, waiting · ⏎ or type to write · ⇧tab hide · \
             / commands · ! shell · \
             ^q quit"
        );
        assert_eq!(
            press(&mut app, KeyCode::Down),
            [Effect::Request(Request::LoadHistory("@lead".into()))],
            "down opens the next chat"
        );
        press(&mut app, KeyCode::Down);
        press(&mut app, KeyCode::Down);
        assert_eq!(app.current, "@developer", "and stops at the last");
        press(&mut app, KeyCode::Up);
        press(&mut app, KeyCode::Up);
        assert_eq!(app.current, "all");
        press(&mut app, KeyCode::Up);
        assert_eq!(app.screen, Screen::Waiting, "above the first is Waiting");
        press(&mut app, KeyCode::Up);
        assert_eq!(app.screen, Screen::Waiting, "and up stops there");
        assert_eq!(
            hint_line(&app),
            "←/→ screens · ↓ channels, bots · esc back to the chat · / commands · ! shell · \
             ^q quit"
        );
        press(&mut app, KeyCode::Down);
        assert_eq!(
            (app.screen, app.focus, app.current.as_str()),
            (Screen::Chat, Focus::Navigating, "all"),
            "Waiting is passed with arrows alone"
        );
        press(&mut app, KeyCode::Up);
        press(&mut app, KeyCode::Right);
        assert_eq!((app.screen, app.focus), (Screen::Board, Focus::Navigating));
        press(&mut app, KeyCode::Left);
        press(&mut app, KeyCode::Up);
        press(&mut app, KeyCode::Esc);
        assert_eq!(
            (app.screen, app.focus, app.current.as_str()),
            (Screen::Chat, Focus::Navigating, "all"),
            "esc goes back to the chat"
        );

        let mut seen = Vec::new();
        for _ in 0..5 {
            press(&mut app, KeyCode::Right);
            seen.push(app.screen);
        }
        assert_eq!(
            seen,
            [
                Screen::Board,
                Screen::Files,
                Screen::Factory,
                Screen::Settings,
                Screen::Settings
            ],
            "right walks the header, past no git until it's built, and stops at its end"
        );
        assert_eq!(app.focus, Focus::Navigating);
        for _ in 0..5 {
            press(&mut app, KeyCode::Left);
        }
        assert_eq!(app.screen, Screen::Chat);
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.focus, Focus::Navigating, "esc has nowhere further out");
    }

    #[test]
    fn enter_or_typing_goes_back_to_the_composer() {
        let mut app = with_bots();
        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.focus, Focus::Typing);
        assert!(app.composer.is_empty(), "enter sends nothing");
        press(&mut app, KeyCode::Esc);
        for letter in "quit".chars() {
            assert_eq!(press(&mut app, KeyCode::Char(letter)), []);
        }
        assert_eq!(
            (app.focus, app.composer.text()),
            (Focus::Typing, "quit"),
            "no letter is a command: it's what you write"
        );
        assert_eq!(ctrl(&mut app, 'q'), [Effect::Quit], "^q leaves, anywhere");
    }

    #[test]
    fn a_screens_own_list_is_one_step_in_and_esc_steps_out() {
        let mut app = with_bots();
        app.update(Msg::Runs(vec![
            run(2, "all", RunStatus::Interrupted),
            run(1, "all", RunStatus::Completed),
        ]));
        press(&mut app, KeyCode::Esc);
        for _ in 0..3 {
            press(&mut app, KeyCode::Right);
        }
        assert_eq!(
            (app.screen, app.focus),
            (Screen::Factory, Focus::Navigating)
        );
        assert_eq!(
            press(&mut app, KeyCode::Char('d')),
            [],
            "not from the header"
        );
        press(&mut app, KeyCode::Down);
        assert_eq!(app.focus, Focus::Within);
        // The runs have a page of their own in it, one more step in.
        app.pick_item_of_factory(Item::Page(Part::Runs));
        press(&mut app, KeyCode::Enter);
        assert_eq!((app.factory.part, app.run_cursor), (Part::Runs, 0));
        press(&mut app, KeyCode::Down);
        assert_eq!(app.run_cursor, 1);
        press(&mut app, KeyCode::Up);
        assert_eq!(
            press(&mut app, KeyCode::Char('r')),
            [Effect::Request(Request::Resume(2))]
        );
        press(&mut app, KeyCode::Up);
        assert_eq!(app.focus, Focus::Navigating, "up from the first run");
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.factory.part, Part::Runs, "it's still what's open");
        press(&mut app, KeyCode::Esc);
        assert_eq!(
            (app.focus, app.factory.part, app.factory_item()),
            (Focus::Within, Part::Overview, Some(Item::Page(Part::Runs)))
        );
        press(&mut app, KeyCode::Esc);
        assert_eq!(
            (app.screen, app.focus),
            (Screen::Factory, Focus::Navigating)
        );
    }

    #[test]
    fn slash_opens_the_commands_from_every_screen_and_from_inside_its_list() {
        // Board and factory lists, the factory's second line, and each screen's header.
        let reach: [(usize, &[KeyCode]); 6] = [
            (1, &[]),
            (1, &[KeyCode::Down]),
            (2, &[]),
            (4, &[]),
            (4, &[KeyCode::Down]),
            (3, &[KeyCode::Down, KeyCode::Right]),
        ];
        for (right, then) in reach {
            let mut app = with_bots();
            app.update(Msg::Runs(vec![run(1, "all", RunStatus::Completed)]));
            press(&mut app, KeyCode::Esc);
            for _ in 0..right {
                press(&mut app, KeyCode::Right);
            }
            for key in then {
                press(&mut app, *key);
            }
            let from = (app.screen, app.focus);
            assert_ne!(from.0, Screen::Chat);
            press(&mut app, KeyCode::Char('/'));
            assert_eq!(
                (app.screen, app.focus, app.composer.text()),
                (Screen::Chat, Focus::Typing, "/"),
                "from {from:?} after {then:?}"
            );
        }
    }

    #[test]
    fn a_card_never_takes_what_you_type_to_move_and_slash_still_opens_commands() {
        use crate::tui::keys::asks::tests::{ask, show};
        let mut app = with_bots();
        press(&mut app, KeyCode::Esc);
        show(&mut app, vec![ask(7, "all", "cargo test", &["cargo test"])]);
        assert_eq!(press(&mut app, KeyCode::Char('x')), [], "not an answer");
        assert!(app.composer.is_empty(), "and the card keeps the letters");
        press(&mut app, KeyCode::Down);
        assert_eq!(app.current, "@lead", "arrows still move");
        press(&mut app, KeyCode::Up);
        crate::tui::keys::asks::tests::settle(&mut app);
        assert!(app.live_card().is_some());
        press(&mut app, KeyCode::Char('/'));
        assert!(app.completion().is_some(), "/ is never an answer");
        assert_eq!(
            app.asks.card_in("all").map(|a| a.id),
            Some(7),
            "neither put off nor answered"
        );
    }

    #[test]
    fn bang_opens_the_shell_in_all_unless_in_a_bot_chat() {
        let mut app = with_bots();
        app.open("general");
        app.focus = Focus::Navigating;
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

    /// A message can have several lines; `!` put before it makes it no
    /// command, as you may not see all that would run.
    #[test]
    fn a_shell_command_of_several_lines_runs_none_of_them() {
        let mut app = App::default();
        app.paste("ls\nrm -rf x");
        press(&mut app, KeyCode::Home);
        ctrl(&mut app, 'a');
        press(&mut app, KeyCode::Up);
        ctrl(&mut app, 'a');
        press(&mut app, KeyCode::Char('!'));
        assert_eq!(app.composer.text(), "!ls\nrm -rf x");
        assert!(press(&mut app, KeyCode::Enter).is_empty());
        assert_eq!(app.composer.text(), "!ls\nrm -rf x", "yours to put right");
        let said = &app.entries().last().expect("a note").text;
        assert!(said.contains("none of it ran"), "{said}");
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
        app.focus = Focus::Navigating;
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
    fn share_shares_the_newest_hidden_output() {
        let mut app = with_bots();
        type_text(&mut app, "/share");
        press(&mut app, KeyCode::Enter);
        assert_eq!(
            app.entries().last().unwrap().text,
            "nothing here is hidden from bots"
        );

        let mut shot = crate::tui::app::tests::message(1, "all", "you", "shell", "$ ls");
        shot.visibility = forge_proto::Visibility::Humans;
        app.update(crate::tui::app::tests::posted(1, &shot));
        assert!(app.entries().last().unwrap().hidden);
        type_text(&mut app, "/share");
        assert_eq!(
            press(&mut app, KeyCode::Enter),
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
