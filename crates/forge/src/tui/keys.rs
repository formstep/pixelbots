//! What each key does, by screen and focus (spec §17.3).
//!
//! The footer shows exactly the keys handled here, from [`hints`].

use super::app::{App, Effect, Focus, RunsTab, Screen};
use forge_proto::{GrantScope, RunStatus};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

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
        if self.editing.is_some() {
            return self.editing_key(key);
        }
        if let Some(id) = self.card().map(|a| a.id) {
            return self.card_key(key, id);
        }
        match (self.screen, self.focus) {
            (Screen::Chat, Focus::Typing) => self.typing(key),
            (Screen::Chat, Focus::Browsing) => self.browsing(key),
            (Screen::Runs, _) => self.runs_key(key),
        }
    }

    fn typing(&mut self, key: KeyEvent) -> Vec<Effect> {
        match key.code {
            KeyCode::Esc if self.confirm.is_some() => self.confirm = None,
            KeyCode::Esc => self.focus = Focus::Browsing,
            KeyCode::Enter => return self.submit(),
            KeyCode::Backspace => {
                self.confirm = None;
                self.composer.pop();
            }
            KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.confirm = None;
                self.composer.clear();
            }
            KeyCode::Char('!') if self.composer.is_empty() => return self.shell_here(),
            KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.confirm = None;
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
        if !self.composer.is_empty() && !self.composer.starts_with('!') {
            self.note("the composer holds a draft; ^u clears it");
            return Vec::new();
        }
        let effects = if self.current.starts_with('@') {
            Vec::new()
        } else {
            self.open("all")
        };
        self.composer = "!".into();
        effects
    }

    /// Share the newest output here that bots can't see yet.
    fn share_here(&mut self) -> Vec<Effect> {
        let hidden = self.entries().iter().rev().find(|e| e.hidden);
        if let Some(id) = hidden.and_then(|e| e.id.clone()) {
            return vec![Effect::Share(id)];
        }
        self.note("nothing here is hidden from bots");
        Vec::new()
    }

    fn runs_key(&mut self, key: KeyEvent) -> Vec<Effect> {
        if key.code == KeyCode::Tab || key.code == KeyCode::BackTab {
            return self.next_runs_tab();
        }
        if self.runs_tab == RunsTab::Log {
            return self.log_key(key);
        }
        let selected = self.runs.get(self.run_cursor).map(|r| r.number);
        match key.code {
            KeyCode::Char('q') => return vec![Effect::Quit],
            KeyCode::Char('g') => self.pending_g = true,
            KeyCode::Esc => self.screen = Screen::Chat,
            KeyCode::Char('j') | KeyCode::Down => {
                self.run_cursor = (self.run_cursor + 1).min(self.runs.len().saturating_sub(1));
            }
            KeyCode::Char('k') | KeyCode::Up => self.run_cursor = self.run_cursor.saturating_sub(1),
            KeyCode::Char('r') => return selected.map(Effect::Resume).into_iter().collect(),
            KeyCode::Char('d') => return selected.map(Effect::Discard).into_iter().collect(),
            KeyCode::Char('!') => return self.shell_here(),
            _ => {}
        }
        Vec::new()
    }

    /// The other tab of the Runs screen; the log loads the first time.
    fn next_runs_tab(&mut self) -> Vec<Effect> {
        self.runs_tab = match self.runs_tab {
            RunsTab::Runs => RunsTab::Log,
            RunsTab::Log => RunsTab::Runs,
        };
        match self.runs_tab {
            RunsTab::Log if !self.log.loaded => vec![Effect::LoadLog(self.log.search.clone())],
            RunsTab::Log => Vec::new(),
            RunsTab::Runs => vec![Effect::LoadRuns],
        }
    }

    /// The log tab: move, and `f` to search (spec §10.4, §17.3).
    fn log_key(&mut self, key: KeyEvent) -> Vec<Effect> {
        if let Some(typed) = &mut self.log.typing {
            match key.code {
                KeyCode::Esc => self.log.typing = None,
                KeyCode::Enter => {
                    self.log.search = typed.trim().to_string();
                    self.log.typing = None;
                    return vec![Effect::LoadLog(self.log.search.clone())];
                }
                KeyCode::Backspace => {
                    typed.pop();
                }
                KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => typed.push(c),
                _ => {}
            }
            return Vec::new();
        }
        match key.code {
            KeyCode::Char('q') => return vec![Effect::Quit],
            KeyCode::Char('g') => self.pending_g = true,
            KeyCode::Char('j') | KeyCode::Down => self.log.down(),
            KeyCode::Char('k') | KeyCode::Up => self.log.up(),
            KeyCode::Char('f') => self.log.typing = Some(self.log.search.clone()),
            KeyCode::Esc if !self.log.search.is_empty() => {
                self.log.search.clear();
                return vec![Effect::LoadLog(String::new())];
            }
            KeyCode::Esc => self.screen = Screen::Chat,
            KeyCode::Char('!') => return self.shell_here(),
            _ => {}
        }
        Vec::new()
    }

    /// A permission ask has the keys: answer it, edit its command, or put
    /// it off (spec §8.4, mockup `QaChat`).
    fn card_key(&mut self, key: KeyEvent, id: u64) -> Vec<Effect> {
        if self
            .card()
            .is_some_and(|a| a.budget.is_some() || a.trust.is_some())
        {
            return self.yes_no_key(key, id);
        }
        let answer = match key.code {
            KeyCode::Char('1') => GrantScope::Once,
            KeyCode::Char('2' | 'y') => GrantScope::Run,
            KeyCode::Char('3') => GrantScope::Mac,
            KeyCode::Char('4') => GrantScope::Team,
            KeyCode::Char('n') => GrantScope::Deny,
            KeyCode::Char('e') => {
                let command = self.edit_for(id).map(String::from).or_else(|| {
                    self.card()
                        .and_then(|a| a.permission.as_ref())
                        .and_then(|p| p.command.clone())
                });
                if let Some(command) = command {
                    self.editing = Some(id);
                    self.composer = command;
                    self.focus = Focus::Typing;
                }
                return Vec::new();
            }
            KeyCode::Esc => {
                self.later.insert(id);
                return Vec::new();
            }
            _ => return Vec::new(),
        };
        let keeps = self
            .card()
            .and_then(|a| a.permission.as_ref())
            .is_some_and(|p| !p.rules.is_empty() && p.only_once.is_none());
        if matches!(answer, GrantScope::Run | GrantScope::Mac | GrantScope::Team) && !keeps {
            self.note("no rule can keep this; allow it once (1) or deny it (n)");
            return Vec::new();
        }
        let command = self.edit_for(id).map(String::from);
        self.edited = None;
        vec![Effect::Resolve {
            id,
            answer,
            command,
        }]
    }

    /// A budget ask (go on once more, or stop the run, spec §7.3) or a
    /// trust ask (apply the change, or keep the version in force, §8.6).
    fn yes_no_key(&mut self, key: KeyEvent, id: u64) -> Vec<Effect> {
        let answer = match key.code {
            KeyCode::Char('y' | '1') => GrantScope::Once,
            KeyCode::Char('n') => GrantScope::Deny,
            KeyCode::Esc => {
                self.later.insert(id);
                return Vec::new();
            }
            _ => return Vec::new(),
        };
        vec![Effect::Resolve {
            id,
            answer,
            command: None,
        }]
    }

    /// Editing an ask's command in the composer: Enter keeps the edit for
    /// the answer you pick next; esc drops it.
    fn editing_key(&mut self, key: KeyEvent) -> Vec<Effect> {
        let Some(id) = self.editing else {
            return Vec::new();
        };
        match key.code {
            KeyCode::Enter => {
                let command = self.composer.trim().to_string();
                self.edited = (!command.is_empty()).then_some((id, command));
                self.editing = None;
                self.composer.clear();
            }
            KeyCode::Esc => {
                self.editing = None;
                self.composer.clear();
            }
            KeyCode::Backspace => {
                self.composer.pop();
            }
            KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.composer.clear();
            }
            KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.composer.push(c);
            }
            _ => {}
        }
        Vec::new()
    }

    /// `g` then a letter: c chat, r runs.
    fn go(&mut self, code: KeyCode) -> Vec<Effect> {
        match code {
            KeyCode::Char('c') => self.screen = Screen::Chat,
            KeyCode::Char('r') => {
                self.screen = Screen::Runs;
                return vec![Effect::LoadRuns];
            }
            _ => {}
        }
        Vec::new()
    }

    /// Enter in the composer: a command, a confirm, or a message.
    fn submit(&mut self) -> Vec<Effect> {
        let text = self.composer.trim().to_string();
        if text.is_empty() {
            return Vec::new();
        }
        if let Some(command) = text.strip_prefix('!') {
            let command = command.trim().to_string();
            if command.is_empty() {
                return Vec::new();
            }
            self.composer.clear();
            return vec![Effect::Shell {
                channel: self.current.clone(),
                command,
            }];
        }
        if let Some(command) = text.strip_prefix('/') {
            self.composer.clear();
            return self.command(command);
        }
        if self.confirm.is_some() || !text.contains('@') {
            return self.send();
        }
        // It may @mention bots: let the daemon say which runs it starts.
        vec![Effect::Preview {
            channel: self.current.clone(),
            text,
        }]
    }

    fn command(&mut self, command: &str) -> Vec<Effect> {
        let mut words = command.split_whitespace();
        let number =
            |w: Option<&str>| w.and_then(|n| n.trim_start_matches('#').parse::<u64>().ok());
        match words.next() {
            Some("quit" | "q") => vec![Effect::Quit],
            Some("doctor") => vec![Effect::Doctor],
            Some("runs") => {
                self.screen = Screen::Runs;
                vec![Effect::LoadRuns]
            }
            Some("asks") => {
                // Bring back the asks you put off.
                self.later.clear();
                if self.asks.is_empty() {
                    self.note("nothing waits on you");
                }
                vec![Effect::LoadAsks]
            }
            Some("git") => match (words.next(), number(words.next())) {
                (Some("restore"), Some(n)) => vec![Effect::GitRestore(n)],
                (Some("restore") | None, None) => vec![Effect::GitSnapshots],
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
                    "resume" => Effect::Resume(n),
                    "cancel" => Effect::Cancel(n),
                    _ => Effect::Discard(n),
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
            Screen::Chat => self
                .runs
                .iter()
                .find(|r| r.channel == self.current && r.status.is_active()),
        };
        run.map(|r| Effect::Cancel(r.number)).into_iter().collect()
    }

    /// `r` in chat: resume the newest interrupted run in this channel.
    fn resume_here(&mut self) -> Vec<Effect> {
        let run = self
            .runs
            .iter()
            .find(|r| r.channel == self.current && r.status == RunStatus::Interrupted);
        if let Some(r) = run {
            return vec![Effect::Resume(r.number)];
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

/// The keys valid right now, for the footer.
pub fn hints(app: &App) -> &'static str {
    if app.editing.is_some() {
        return "⏎ keep edit · esc drop edit";
    }
    if let Some(card) = app.card() {
        if card.budget.is_some() {
            return "y go on · n stop the run · esc later";
        }
        if let Some(t) = &card.trust {
            return match t.change.as_str() {
                "new" => "y trust it · n leave it out · esc later",
                "deleted" => "y accept the deletion · n keep it · esc later",
                _ => "y trust the change · n keep the old version · esc later",
            };
        }
        return "1–4 allow · y this run · n deny · e edit · esc later";
    }
    let shell = app.composer.starts_with('!');
    match (app.screen, app.focus, app.confirm.is_some()) {
        (Screen::Chat, Focus::Typing, _) if shell => "⏎ run in your shell · esc browse · ^u clear",
        (Screen::Chat, Focus::Typing, true) => "⏎ start · esc edit",
        (Screen::Chat, Focus::Typing, false) => {
            "⏎ send · esc browse · ^j/^k channel · ^c stop run · / commands"
        }
        (Screen::Chat, Focus::Browsing, _) => {
            "j/k move · ⏎ open · i write · @ ask · ! shell · s share · r resume · g r runs · q quit"
        }
        (Screen::Runs, _, _) if app.runs_tab == RunsTab::Log => {
            if app.log.typing.is_some() {
                "⏎ search · esc cancel"
            } else if app.log.search.is_empty() {
                "j/k move · f find · tab runs · ! shell · esc chat · q quit"
            } else {
                "j/k move · f find · esc clear search · tab runs · q quit"
            }
        }
        (Screen::Runs, _, _) => {
            "j/k move · r resume · d discard · ^c stop · tab log · ! shell · esc chat · q quit"
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::tui::app::Msg;
    use forge_proto::{ApprovalInfo, BotInfo, BotStatus, PlannedRun, PostPreview, RunSummary};

    fn press(app: &mut App, code: KeyCode) -> Vec<Effect> {
        app.key(KeyEvent::new(code, KeyModifiers::NONE))
    }

    fn ctrl(app: &mut App, c: char) -> Vec<Effect> {
        app.key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL))
    }

    fn type_text(app: &mut App, text: &str) {
        for c in text.chars() {
            press(app, KeyCode::Char(c));
        }
    }

    fn with_bots() -> App {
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

    fn run(number: u64, channel: &str, status: RunStatus) -> RunSummary {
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
        }
    }

    fn planned(bot: &str) -> PlannedRun {
        PlannedRun {
            bot: bot.into(),
            provider: "xai".into(),
            model: "grok".into(),
        }
    }

    #[test]
    fn a_mention_is_previewed_then_needs_a_second_enter() {
        let mut app = with_bots();
        type_text(&mut app, "@developer fix it");
        let asked = press(&mut app, KeyCode::Enter);
        assert_eq!(
            asked,
            [Effect::Preview {
                channel: "all".into(),
                text: "@developer fix it".into()
            }]
        );
        app.update(Msg::Preview {
            text: "@developer fix it".into(),
            preview: PostPreview {
                mentioned: true,
                runs: vec![planned("developer")],
                unknown_mentions: Vec::new(),
            },
        });
        assert_eq!(app.confirm, Some(vec![planned("developer")]));
        assert_eq!(
            press(&mut app, KeyCode::Enter),
            [Effect::Post {
                channel: "all".into(),
                text: "@developer fix it".into()
            }]
        );
        assert!(app.composer.is_empty() && app.confirm.is_none());
    }

    #[test]
    fn esc_cancels_the_confirm_and_then_leaves_typing() {
        let mut app = with_bots();
        type_text(&mut app, "@developer x");
        app.confirm = Some(vec![planned("developer")]);
        press(&mut app, KeyCode::Esc);
        assert!(app.confirm.is_none());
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
            [Effect::Post { .. }]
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
        assert!(matches!(sent[..], [Effect::Post { .. }]));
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
        assert!(effects.is_empty() && app.confirm.is_none());
    }

    #[test]
    fn slash_commands_run_locally() {
        let mut app = App::default();
        type_text(&mut app, "/doctor");
        assert_eq!(press(&mut app, KeyCode::Enter), [Effect::Doctor]);
        type_text(&mut app, "/resume #7");
        assert_eq!(press(&mut app, KeyCode::Enter), [Effect::Resume(7)]);
        type_text(&mut app, "/git restore 4");
        assert_eq!(press(&mut app, KeyCode::Enter), [Effect::GitRestore(4)]);
        type_text(&mut app, "/git");
        assert_eq!(press(&mut app, KeyCode::Enter), [Effect::GitSnapshots]);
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
        assert_eq!(press(&mut app, KeyCode::Char('r')), [Effect::Resume(2)]);
    }

    #[test]
    fn ctrl_c_stops_the_live_run_here() {
        let mut app = App::default();
        app.update(Msg::Runs(vec![run(4, "all", RunStatus::Running)]));
        assert_eq!(ctrl(&mut app, 'c'), [Effect::Cancel(4)]);
    }

    #[test]
    fn ctrl_j_walks_channels_then_bot_chats() {
        let mut app = with_bots();
        assert_eq!(
            ctrl(&mut app, 'j'),
            [Effect::LoadHistory("@product-owner".into())]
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
        assert_eq!(app.composer, "q", "q is text while typing");
        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Char('g'));
        assert_eq!(press(&mut app, KeyCode::Char('r')), [Effect::LoadRuns]);
        assert_eq!(app.screen, Screen::Runs);
        assert_eq!(press(&mut app, KeyCode::Char('q')), [Effect::Quit]);
    }

    pub(crate) fn ask(id: u64, channel: &str, command: &str, rules: &[&str]) -> ApprovalInfo {
        ApprovalInfo {
            id,
            kind: forge_proto::ApprovalKind::Permission,
            status: forge_proto::ApprovalStatus::Pending,
            run: Some(1),
            requested_by: "developer".into(),
            channel: Some(channel.into()),
            permission: Some(forge_proto::PermissionAsk {
                tool: "run_command".into(),
                command: Some(command.into()),
                asking: vec![command.into()],
                file_op: None,
                path: None,
                cwd: "/code/shop".into(),
                reason: Some("check the fix".into()),
                rules: rules.iter().map(ToString::to_string).collect(),
                only_once: None,
            }),
            budget: None,
            trust: None,
            answer: None,
            created_at_ms: 0,
        }
    }

    pub(crate) fn budget_ask(id: u64, channel: &str) -> ApprovalInfo {
        ApprovalInfo {
            kind: forge_proto::ApprovalKind::Budget,
            permission: None,
            budget: Some(forge_proto::BudgetAsk {
                budget: "tool_calls".into(),
                reached: "its tool-call budget (2 calls)".into(),
                more: "2 more tool calls".into(),
            }),
            ..ask(id, channel, "", &[])
        }
    }

    #[test]
    fn an_ask_takes_the_keys_until_answered_or_put_off() {
        let mut app = App::default();
        app.update(Msg::Asks(vec![ask(
            7,
            "all",
            "cargo test",
            &["cargo test"],
        )]));
        type_text(&mut app, "hi");
        assert!(
            app.composer.is_empty(),
            "the card has the keys, not the composer"
        );
        assert_eq!(
            press(&mut app, KeyCode::Char('y')),
            [Effect::Resolve {
                id: 7,
                answer: GrantScope::Run,
                command: None
            }]
        );
        for (key, answer) in [
            ('1', GrantScope::Once),
            ('3', GrantScope::Mac),
            ('4', GrantScope::Team),
            ('n', GrantScope::Deny),
        ] {
            let effects = press(&mut app, KeyCode::Char(key));
            assert_eq!(
                effects,
                [Effect::Resolve {
                    id: 7,
                    answer,
                    command: None
                }]
            );
        }
        press(&mut app, KeyCode::Esc);
        assert!(app.card().is_none(), "put off");
        type_text(&mut app, "hi");
        assert_eq!(app.composer, "hi");
        app.composer.clear();
        type_text(&mut app, "/asks");
        assert_eq!(press(&mut app, KeyCode::Enter), [Effect::LoadAsks]);
        assert!(app.card().is_some(), "/asks brings it back");
    }

    #[test]
    fn an_edited_command_goes_with_the_answer() {
        let mut app = App::default();
        app.update(Msg::Asks(vec![ask(
            7,
            "all",
            "cargo test",
            &["cargo test"],
        )]));
        press(&mut app, KeyCode::Char('e'));
        assert_eq!(app.composer, "cargo test");
        type_text(&mut app, " -p shop");
        press(&mut app, KeyCode::Enter);
        assert!(app.composer.is_empty());
        assert_eq!(
            press(&mut app, KeyCode::Char('1')),
            [Effect::Resolve {
                id: 7,
                answer: GrantScope::Once,
                command: Some("cargo test -p shop".into())
            }]
        );
        assert_eq!(app.edited, None, "an edit is used once");
    }

    #[test]
    fn an_ask_no_rule_can_keep_is_allowed_once_or_denied() {
        let mut app = App::default();
        app.update(Msg::Asks(vec![ask(7, "all", "weird", &[])]));
        assert!(press(&mut app, KeyCode::Char('3')).is_empty());
        assert!(press(&mut app, KeyCode::Char('y')).is_empty());
        assert_eq!(press(&mut app, KeyCode::Char('1')).len(), 1);
    }

    #[test]
    fn an_ask_waits_while_you_write_a_message() {
        let mut app = App::default();
        type_text(&mut app, "ok");
        app.update(Msg::Asks(vec![ask(7, "all", "rm -rf x", &["rm -rf x"])]));
        type_text(&mut app, "y");
        assert_eq!(app.composer, "oky", "a typed y answers nothing");
        assert!(
            press(&mut app, KeyCode::Enter)
                .iter()
                .all(|e| !matches!(e, Effect::Resolve { .. }))
        );
    }

    #[test]
    fn a_policy_capped_ask_is_allowed_once_or_denied() {
        let mut app = App::default();
        let mut capped = ask(7, "all", "curl x", &["curl …"]);
        if let Some(p) = capped.permission.as_mut() {
            p.only_once = Some("a factory policy asks each time for `curl x`".into());
        }
        app.update(Msg::Asks(vec![capped]));
        for key in ['2', 'y', '3', '4'] {
            assert!(
                press(&mut app, KeyCode::Char(key)).is_empty(),
                "{key} keeps nothing"
            );
        }
        assert_eq!(press(&mut app, KeyCode::Char('n')).len(), 1);
    }

    #[test]
    fn asks_elsewhere_dont_take_the_keys() {
        let mut app = App::default();
        app.update(Msg::Asks(vec![ask(
            7,
            "@developer",
            "cargo test",
            &["cargo test"],
        )]));
        type_text(&mut app, "y");
        assert_eq!(app.composer, "y");
        assert_eq!(app.waiting(), 1, "it still counts as waiting");
    }

    #[test]
    fn bang_opens_the_shell_in_all_unless_in_a_bot_chat() {
        let mut app = with_bots();
        app.open("general");
        app.focus = Focus::Browsing;
        press(&mut app, KeyCode::Char('!'));
        assert_eq!((app.current.as_str(), app.composer.as_str()), ("all", "!"));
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
    fn bang_never_drops_a_draft() {
        let mut app = with_bots();
        type_text(&mut app, "half a thought");
        app.focus = Focus::Browsing;
        press(&mut app, KeyCode::Char('!'));
        assert_eq!(app.composer, "half a thought");
        type_text(&mut app, "!");
        assert_eq!(app.composer, "half a thought!", "typed mid-draft it's text");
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
        shot.visibility = "humans".into();
        app.update(crate::tui::app::tests::posted(1, &shot));
        assert!(app.entries().last().unwrap().hidden);
        assert_eq!(
            press(&mut app, KeyCode::Char('s')),
            [Effect::Share("m1".into())]
        );
        shot.visibility = "all".into();
        app.update(Msg::Event(forge_proto::EventRecord {
            kind: "message.shared".into(),
            ..match crate::tui::app::tests::posted(2, &shot) {
                Msg::Event(e) => e,
                _ => unreachable!(),
            }
        }));
        assert!(!app.entries().last().unwrap().hidden, "shared");
    }

    #[test]
    fn the_log_tab_loads_once_and_searches() {
        let mut app = with_bots();
        app.focus = Focus::Browsing;
        press(&mut app, KeyCode::Char('g'));
        press(&mut app, KeyCode::Char('r'));
        assert_eq!(
            press(&mut app, KeyCode::Tab),
            [Effect::LoadLog(String::new())]
        );
        assert_eq!(app.runs_tab, RunsTab::Log);
        app.update(Msg::Log {
            search: String::new(),
            events: Vec::new(),
        });
        press(&mut app, KeyCode::Tab);
        assert_eq!(press(&mut app, KeyCode::Tab), [], "loaded already");

        press(&mut app, KeyCode::Char('f'));
        type_text(&mut app, "cargo q");
        assert_eq!(app.screen, Screen::Runs, "q is typed, not quit");
        press(&mut app, KeyCode::Backspace);
        press(&mut app, KeyCode::Backspace);
        assert_eq!(
            press(&mut app, KeyCode::Enter),
            [Effect::LoadLog("cargo".into())]
        );
        assert_eq!(
            hints(&app),
            "j/k move · f find · esc clear search · tab runs · q quit"
        );
        assert_eq!(
            press(&mut app, KeyCode::Esc),
            [Effect::LoadLog(String::new())]
        );
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.screen, Screen::Chat);
    }

    pub(crate) fn trust_ask(id: u64, change: &str) -> ApprovalInfo {
        ApprovalInfo {
            kind: forge_proto::ApprovalKind::Trust,
            requested_by: "forge".into(),
            permission: None,
            trust: Some(forge_proto::TrustAsk {
                path: "bots/developer/bot.toml".into(),
                change: change.into(),
                sha256: "abc".into(),
            }),
            ..ask(id, "all", "", &[])
        }
    }

    #[test]
    fn a_trust_ask_applies_or_keeps() {
        let mut app = with_bots();
        app.update(Msg::Asks(vec![trust_ask(6, "changed")]));
        assert_eq!(
            hints(&app),
            "y trust the change · n keep the old version · esc later"
        );
        assert!(press(&mut app, KeyCode::Char('2')).is_empty());
        assert!(press(&mut app, KeyCode::Char('e')).is_empty());
        assert_eq!(
            press(&mut app, KeyCode::Char('y')),
            [Effect::Resolve {
                id: 6,
                answer: GrantScope::Once,
                command: None
            }]
        );
        assert_eq!(
            press(&mut app, KeyCode::Char('n')),
            [Effect::Resolve {
                id: 6,
                answer: GrantScope::Deny,
                command: None
            }]
        );
        app.update(Msg::Asks(vec![trust_ask(7, "new")]));
        assert_eq!(hints(&app), "y trust it · n leave it out · esc later");
    }

    #[test]
    fn a_budget_ask_goes_on_or_stops() {
        let mut app = with_bots();
        app.update(Msg::Asks(vec![budget_ask(5, "all")]));
        assert_eq!(hints(&app), "y go on · n stop the run · esc later");
        assert!(
            press(&mut app, KeyCode::Char('3')).is_empty(),
            "no rule to keep"
        );
        assert!(
            press(&mut app, KeyCode::Char('e')).is_empty(),
            "nothing to edit"
        );
        assert_eq!(
            press(&mut app, KeyCode::Char('y')),
            [Effect::Resolve {
                id: 5,
                answer: GrantScope::Once,
                command: None
            }]
        );
        assert_eq!(
            press(&mut app, KeyCode::Char('n')),
            [Effect::Resolve {
                id: 5,
                answer: GrantScope::Deny,
                command: None
            }]
        );
        press(&mut app, KeyCode::Esc);
        assert!(app.card().is_none(), "put off");
    }
}
