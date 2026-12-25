//! The keys of the Board screen (spec §10.1, §17.3, mockup `Board`):
//! moving between columns and cards, a card open with its comments and
//! activity, and the line a comment is written on, where letters are text.
//! No key moves, adds, assigns or edits a card: you ask a bot, in the
//! prompt under the page (ADR 38).

use super::Hint;
use super::hints::ASK;
use crate::tui::app::{self, App, Effect, Focus, Request, Screen};
use crate::tui::board::{Awaiting, BoardCall, Prompt};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

impl App {
    pub(super) fn board_key(&mut self, key: KeyEvent) -> Vec<Effect> {
        if self.board.prompt.is_some() {
            return self.prompt_key(key);
        }
        let shared = self.card_key_on_board(key.code);
        if let Some(effects) = shared {
            return effects;
        }
        if self.board.open.is_some() {
            match key.code {
                KeyCode::Esc => {
                    let back_to = self.board.back_to;
                    self.close_card();
                    if let Some((screen, focus)) = back_to {
                        return self.show(screen, focus);
                    }
                }
                KeyCode::Char('j') | KeyCode::Down => self.scroll_card(1),
                KeyCode::Char('k') | KeyCode::Up => self.scroll_card(-1),
                _ => {}
            }
            return Vec::new();
        }
        match key.code {
            KeyCode::Esc => self.step_out(),
            // Up from the top card is the header again.
            KeyCode::Char('k') | KeyCode::Up if self.board.row() == 0 => self.step_out(),
            KeyCode::Char('h') | KeyCode::Left => self.board.step_column(-1),
            KeyCode::Char('l') | KeyCode::Right => self.board.step_column(1),
            KeyCode::Char('j') | KeyCode::Down => self.board.step_card(1),
            KeyCode::Char('k') | KeyCode::Up => self.board.step_card(-1),
            KeyCode::Enter => return self.open_current_card(),
            KeyCode::Char('p') => return app::board(self.board.step_board(1)),
            KeyCode::Char('P') => return app::board(self.board.step_board(-1)),
            _ => {}
        }
        Vec::new()
    }

    /// Open the card the keys are on, with its comments and activity.
    pub(in crate::tui) fn open_current_card(&mut self) -> Vec<Effect> {
        let Some(n) = self.board.current().map(|c| c.number) else {
            return Vec::new();
        };
        self.board.open = Some(n);
        self.board.back_to = None;
        self.board.detail = None;
        self.board.scroll = 0;
        let mut effects = board(BoardCall::Open(n));
        effects.push(Self::read_card(n));
        effects
    }

    /// Go back from the open card to the board, the keys on the card there;
    /// whether one was open.
    pub(in crate::tui) fn close_card(&mut self) -> bool {
        self.board.detail = None;
        self.board.back_to = None;
        let was_open = self.board.open.take().is_some();
        if was_open {
            self.focus = Focus::Within;
        }
        was_open
    }

    /// The board of `project`, the keys in it.
    pub(in crate::tui) fn go_to_board(&mut self, project: &str) -> Vec<Effect> {
        self.focus = Focus::Within;
        app::board(self.board.show_project(project))
    }

    /// Scroll the open card `by` rows, no further than its last.
    pub(in crate::tui) fn scroll_card(&mut self, by: isize) {
        let most = crate::tui::view::card_scroll_most(self);
        // Scrolled past its end in a shorter terminal, it's at its end now.
        let from = self.board.scroll.min(most);
        self.board.scroll = from.saturating_add_signed(by).min(most);
    }

    /// The keys that act on a card, on the board and in an open card
    /// alike; `None` if the key isn't one of them.
    fn card_key_on_board(&mut self, code: KeyCode) -> Option<Vec<Effect>> {
        let changes = matches!(code, KeyCode::Char('c' | ' '));
        if changes && self.board.awaiting.is_some() {
            return Some(Vec::new());
        }
        let effects = match code {
            KeyCode::Char('o') => self.open_run(),
            // Pauses a card's workflow run, or lets one you paused go on;
            // never one a step paused, which asks you.
            KeyCode::Char(' ') => self.hold_card(),
            KeyCode::Char('c') => {
                if let Some(card) = self.board.current() {
                    self.board.prompt = Some(Prompt::on(card.number));
                }
                Vec::new()
            }
            _ => return None,
        };
        Some(effects)
    }

    /// `o`: the runs' page, on the run the card started.
    fn open_run(&mut self) -> Vec<Effect> {
        let Some(n) = self.board.run_of() else {
            self.board.notice = Some(crate::tui::board::Notice::refusal(
                "this card hasn't started a run".into(),
            ));
            return Vec::new();
        };
        self.go_to_run(n)
    }

    fn prompt_key(&mut self, key: KeyEvent) -> Vec<Effect> {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let Some(prompt) = &mut self.board.prompt else {
            return Vec::new();
        };
        if key.code == KeyCode::Esc {
            // Confirming a comment's runs, esc goes back to writing it.
            if prompt.confirm.take().is_some() {
                return Vec::new();
            }
            self.board.prompt = None;
            self.board.awaiting = None;
            return Vec::new();
        }
        if key.code == KeyCode::Enter {
            return self.submit_prompt();
        }
        // An edit asks again what the comment would start.
        if edit_line(key.code, ctrl, &mut prompt.text) {
            prompt.confirm = None;
        }
        Vec::new()
    }

    /// ⏎ in a comment: send it, and keep it until forged answers; once.
    fn submit_prompt(&mut self) -> Vec<Effect> {
        if self.board.awaiting.is_some() {
            return Vec::new();
        }
        let Some(prompt) = self.board.prompt.as_ref().filter(|p| p.is_written_in()) else {
            return Vec::new();
        };
        let (number, text) = (prompt.number, prompt.text.trim().to_string());
        // First what it would start; confirmed, it's sent.
        let call = match prompt.confirm {
            Some(_) => BoardCall::Comment { number, text },
            None => BoardCall::CommentPreview { number, text },
        };
        self.board.awaiting = Some(Awaiting::Prompt);
        board(call)
    }
}

/// A key in a one-line prompt; whether it changed the line.
fn edit_line(code: KeyCode, ctrl: bool, text: &mut String) -> bool {
    match code {
        KeyCode::Backspace => text.pop().is_some(),
        KeyCode::Char('u') if ctrl => !std::mem::take(text).is_empty(),
        KeyCode::Char(c) if !ctrl => {
            text.push(c);
            true
        }
        _ => false,
    }
}

fn board(call: BoardCall) -> Vec<Effect> {
    vec![Effect::Request(Request::Board(call))]
}

/// The keys valid on the board right now.
pub fn hints(app: &App) -> Vec<Hint> {
    let pairs: &[(&'static str, &'static str)] = match &app.board.prompt {
        Some(prompt) if prompt.confirm.is_some() => &[("⏎", "comment and start"), ("esc", "edit")],
        Some(_) => &[("⏎", "comment"), ("esc", "cancel"), ("^u", "clear")],
        None if app.board.open.is_some() => {
            let back = app
                .board
                .back_to
                .map_or(Screen::Board, |(screen, _)| screen);
            &[
                ASK,
                ("c", "comment"),
                ("o", "open run"),
                ("esc", back.name()),
            ]
        }
        None if app.board.current().is_none() => &[("←/→", "column"), ASK, ("esc", "screens")],
        None => &[
            ("←/→", "column"),
            ("↑/↓", "card"),
            ("⏎", "open"),
            ASK,
            ("c", "comment"),
            ("o", "open run"),
            ("esc", "screens"),
        ],
    };
    let mut hints: Vec<Hint> = pairs
        .iter()
        .filter(|(k, _)| *k != "o" || app.board.run_of().is_some())
        .map(|(k, l)| ((*k).into(), (*l).into()))
        .collect();
    // How to move comes first, where there's more than the screen shows.
    if app.board.prompt.is_none()
        && app.board.open.is_some()
        && crate::tui::view::card_scroll_most(app) > 0
    {
        hints.insert(0, ("↑/↓".into(), "scroll".into()));
    }
    if app.board.prompt.is_none() && app.board.open.is_none() && app.board.has_others() {
        // After the arrows, which move on the one that's shown.
        let arrows = hints.iter().take_while(|(k, _)| k.contains(['→', '↓']));
        hints.insert(arrows.count(), ("p".into(), "next board".into()));
    }
    if app.board.prompt.is_none()
        && let Some(hold) = app.board.hold_hint()
    {
        // First of what acts on the card, where a narrow footer still shows
        // it.
        let ask = hints.iter().position(|(k, _)| *k == ASK.0);
        let at = ask.map_or(0, |i| i + 1);
        hints.insert(at, ("space".into(), hold.hint().into()));
    }
    hints
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::tui::app::{Msg, Part};
    use crate::tui::board::tests::{board as cards, card, running, workflows};
    use crate::tui::board::{BoardMsg, Commented, Hold, shown_tests};
    use crate::tui::keys::tests::{ctrl, hint_line, planned, press, run, type_text, with_bots};
    use forge_proto::{CardColumn, CardWorkflowRun, PostPreview, RunStatus, Set, WorkflowStatus};

    /// The app on the board, loaded with the canvas's cards.
    pub(crate) fn on_board() -> App {
        let mut app = with_bots();
        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Right);
        press(&mut app, KeyCode::Down);
        app.update(Msg::Board(BoardMsg::Loaded(cards())));
        app
    }

    fn call(effects: &[Effect]) -> Option<&BoardCall> {
        match effects {
            [Effect::Request(Request::Board(call))] => Some(call),
            _ => None,
        }
    }

    /// Without a card under the keys, no key that acts on one is named, and
    /// `o` only for one that has a run.
    #[test]
    fn the_footer_names_only_keys_the_card_takes() {
        let mut app = on_board();
        assert!(hint_line(&app).contains("c comment"), "{}", hint_line(&app));
        assert!(!hint_line(&app).contains("open run"), "#64 has none");
        app.board.pick(61);
        assert!(hint_line(&app).contains("o open run"));
        app.board.column = 3;
        app.board.selected = None;
        assert_eq!(
            hint_line(&app),
            "←/→ column · tab ask · ⇧tab hide · esc screens · / commands · ! shell"
        );
    }

    #[test]
    fn right_of_the_chat_is_the_board_and_down_steps_into_its_cards() {
        let mut app = with_bots();
        press(&mut app, KeyCode::Esc);
        let loads = press(&mut app, KeyCode::Right);
        assert_eq!((app.screen, app.focus), (Screen::Board, Focus::Navigating));
        let wanted = [
            BoardCall::Load(None),
            BoardCall::Boards,
            BoardCall::Workflows,
        ]
        .map(|c| Effect::Request(Request::Board(c)));
        assert_eq!(
            loads, wanted,
            "the board, and the workflows `/workflow` offers"
        );
        assert_eq!(
            hint_line(&app),
            "←/→ screens · ↓ cards · tab ask · ⇧tab hide · / commands · ! shell · ^q quit"
        );
        app.update(Msg::Board(BoardMsg::Loaded(cards())));
        for letter in ['c', 'o', ' ', 'q'] {
            assert_eq!(press(&mut app, KeyCode::Char(letter)), [], "{letter}");
        }
        assert_eq!(app.board.prompt, None, "no letter acts from the header");
        assert_eq!(app.dialog, None);
        press(&mut app, KeyCode::Down);
        assert_eq!(app.focus, Focus::Within);
        assert_eq!(
            hint_line(&app),
            "←/→ column · ↑/↓ card · ⏎ open · tab ask · ⇧tab hide · c comment · esc screens · / commands · \
             ! shell"
        );
        press(&mut app, KeyCode::Right);
        assert_eq!(
            app.screen,
            Screen::Board,
            "in the cards, → is the next column"
        );
        press(&mut app, KeyCode::Esc);
        assert_eq!((app.screen, app.focus), (Screen::Board, Focus::Navigating));
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Left);
        assert_eq!(app.board.row(), 0);
        press(&mut app, KeyCode::Up);
        assert_eq!(app.focus, Focus::Navigating, "up from the top card too");
        press(&mut app, KeyCode::Left);
        assert_eq!(app.screen, Screen::Chat);
    }

    #[test]
    fn p_shows_the_next_projects_board() {
        let mut app = on_board();
        assert!(!hint_line(&app).contains("next board"), "there's one");
        assert_eq!(press(&mut app, KeyCode::Char('p')), []);
        app.update(Msg::Board(BoardMsg::Boards(shown_tests::boards())));
        assert!(hint_line(&app).starts_with("←/→ column · ↑/↓ card · p next board"));
        let load = |project: &str| {
            [BoardCall::Load(Some(project.into())), BoardCall::Boards]
                .map(|c| Effect::Request(Request::Board(c)))
        };
        assert_eq!(press(&mut app, KeyCode::Char('p')), load("web"));
        assert_eq!(press(&mut app, KeyCode::Char('P')), load("shop"));
    }

    #[test]
    fn arrows_and_hjkl_move_between_columns_and_cards() {
        let mut app = on_board();
        let at = |app: &App| app.board.current().map(|c| c.number);
        assert_eq!(at(&app), Some(64));
        press(&mut app, KeyCode::Down);
        assert_eq!(at(&app), Some(65));
        press(&mut app, KeyCode::Char('k'));
        press(&mut app, KeyCode::Char('j'));
        press(&mut app, KeyCode::Char('l'));
        assert_eq!(at(&app), Some(63));
        press(&mut app, KeyCode::Right);
        assert_eq!(at(&app), Some(61));
        press(&mut app, KeyCode::Left);
        press(&mut app, KeyCode::Char('h'));
        assert_eq!(at(&app), Some(64));
    }

    /// Moving, adding, assigning and editing a card is what you ask a bot
    /// for (ADR 38): no letter does it, on the board or in an open card, and
    /// the footer names none.
    #[test]
    fn no_letter_changes_a_card() {
        let mut app = on_board();
        for open in [None, Some(64)] {
            app.board.open = open;
            for letter in ['<', '>', 'a', 'e', '@'] {
                assert_eq!(press(&mut app, KeyCode::Char(letter)), [], "{letter}");
                assert_eq!((app.screen, app.focus), (Screen::Board, Focus::Within));
                assert_eq!((&app.board.prompt, &app.dialog), (&None, &None), "{letter}");
                assert!(app.composer.is_empty(), "{letter}");
            }
            let hints = hint_line(&app);
            for gone in ["</>", "add card", "edit", "assign"] {
                assert!(!hints.contains(gone), "{gone}: {hints}");
            }
        }
    }

    #[test]
    fn enter_opens_a_card_where_c_comments_and_esc_goes_back() {
        let mut app = on_board();
        let written = Request::LoadHistory("#64".into());
        assert_eq!(
            press(&mut app, KeyCode::Enter),
            [Request::Board(BoardCall::Open(64)), written].map(Effect::Request)
        );
        assert!(hint_line(&app).starts_with("tab ask · ⇧tab hide · c comment"));
        press(&mut app, KeyCode::Char('c'));
        assert_eq!(
            press(&mut app, KeyCode::Enter),
            [],
            "an empty comment isn't sent"
        );
        type_text(&mut app, "esc? no: q");
        let asked = BoardCall::CommentPreview {
            number: 64,
            text: "esc? no: q".into(),
        };
        assert_eq!(call(&press(&mut app, KeyCode::Enter)), Some(&asked));
        assert_eq!(press(&mut app, KeyCode::Enter), [], "once");
        let sent = app.update(Msg::Board(BoardMsg::Previewed {
            number: 64,
            text: "esc? no: q".into(),
            preview: PostPreview {
                mentioned: false,
                channel: String::new(),
                note: None,
                runs: Vec::new(),
                unknown_mentions: Vec::new(),
            },
        }));
        assert_eq!(
            call(&sent),
            Some(&BoardCall::Comment {
                number: 64,
                text: "esc? no: q".into()
            }),
            "a note, which starts nobody: sent as it is"
        );
        app.update(Msg::Board(BoardMsg::Commented(Ok(Commented {
            number: 64,
            started: Vec::new(),
            unknown: Vec::new(),
        }))));
        assert_eq!(app.board.prompt, None);
        press(&mut app, KeyCode::Esc);
        assert_eq!((app.board.open, app.screen), (None, Screen::Board));
    }

    /// Nothing on the board says that a comment that names nobody may start
    /// the card's bot, so it's confirmed too.
    #[test]
    fn a_comment_that_names_nobody_and_starts_a_bot_is_confirmed() {
        let mut app = on_board();
        app.board.pick(61);
        press(&mut app, KeyCode::Char('c'));
        type_text(&mut app, "quote them");
        press(&mut app, KeyCode::Enter);
        let previewed = Msg::Board(BoardMsg::Previewed {
            number: 61,
            text: "quote them".into(),
            preview: PostPreview {
                mentioned: false,
                channel: String::new(),
                note: None,
                runs: vec![planned("developer")],
                unknown_mentions: Vec::new(),
            },
        });
        assert_eq!(app.update(previewed), [], "not sent yet");
        assert!(hint_line(&app).starts_with("⏎ comment and start"));
        let sent = BoardCall::Comment {
            number: 61,
            text: "quote them".into(),
        };
        assert_eq!(call(&press(&mut app, KeyCode::Enter)), Some(&sent));
    }

    #[test]
    fn a_comment_that_mentions_a_bot_says_what_it_starts_before_it_is_sent() {
        let mut app = on_board();
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Char('c'));
        type_text(&mut app, "@qa check @ghost");
        press(&mut app, KeyCode::Enter);
        let preview = |app: &mut App| {
            app.update(Msg::Board(BoardMsg::Previewed {
                number: 64,
                text: "@qa check @ghost".into(),
                preview: PostPreview {
                    mentioned: true,
                    channel: String::new(),
                    note: None,
                    runs: vec![planned("qa")],
                    unknown_mentions: vec!["ghost".into()],
                },
            }))
        };
        assert_eq!(preview(&mut app), [], "nothing sent before you confirm");
        let folded = crate::tui::view::tests::screen(&app, 120, 30);
        assert!(
            folded.contains("starts qa to answer on the card · no bot @ghost"),
            "who it starts, without the model, with details off: {folded}"
        );
        app.switch_details();
        let shown = crate::tui::view::tests::screen(&app, 120, 30);
        assert!(
            shown.contains("starts qa (sonnet) to answer on the card · no bot @ghost"),
            "{shown}"
        );
        app.switch_details();
        assert!(hint_line(&app).starts_with("⏎ comment and start"));
        // An edit asks again.
        press(&mut app, KeyCode::Backspace);
        assert!(!crate::tui::view::tests::screen(&app, 120, 30).contains("starts qa"));
        type_text(&mut app, "t");
        press(&mut app, KeyCode::Enter);
        preview(&mut app);
        // esc goes back to writing, keeping what you wrote.
        press(&mut app, KeyCode::Esc);
        assert!(matches!(
            &app.board.prompt,
            Some(Prompt { text, confirm: None, .. }) if text == "@qa check @ghost"
        ));
        press(&mut app, KeyCode::Enter);
        preview(&mut app);
        assert_eq!(
            call(&press(&mut app, KeyCode::Enter)),
            Some(&BoardCall::Comment {
                number: 64,
                text: "@qa check @ghost".into()
            })
        );
        app.update(Msg::Board(BoardMsg::Commented(Ok(Commented {
            number: 64,
            started: vec![("qa".into(), 152)],
            unknown: vec!["ghost".into()],
        }))));
        assert_eq!(
            app.board.notice.as_ref().map(|n| n.text.as_str()),
            Some("commented on #64 · started qa as run #152 · asked nobody for @ghost")
        );
    }

    fn said(app: &App) -> Option<(&str, bool)> {
        app.board
            .notice
            .as_ref()
            .map(|n| (n.text.as_str(), n.refused))
    }

    /// #61, at work, with workflow run #3 as `status` says.
    fn working(app: &mut App, status: WorkflowStatus, you_paused: bool) {
        let mut board = cards();
        board.cards[3].workflow_run = Some(CardWorkflowRun {
            number: 3,
            workflow: "feature".into(),
            status,
            you_paused,
        });
        app.update(Msg::Board(BoardMsg::Loaded(board)));
    }

    #[test]
    fn space_pauses_a_cards_workflow_run_and_lets_only_one_you_paused_go_on() {
        let mut app = on_board();
        assert_eq!(press(&mut app, KeyCode::Char(' ')), []);
        assert_eq!(said(&app), Some(("nothing goes on #64 to pause", true)));
        press(&mut app, KeyCode::Char('l'));
        press(&mut app, KeyCode::Char('l'));
        assert_eq!(press(&mut app, KeyCode::Char(' ')), [], "a bot's run");
        assert_eq!(
            said(&app),
            Some(("only a workflow run pauses; ^c stops run #152", true))
        );
        assert!(!hint_line(&app).contains("space"), "{}", hint_line(&app));

        working(&mut app, WorkflowStatus::Running, false);
        assert!(
            hint_line(&app).contains("tab ask · ⇧tab hide · space pause · c comment"),
            "{}",
            hint_line(&app)
        );
        let paused = press(&mut app, KeyCode::Char(' '));
        let pause = BoardCall::Hold {
            run: 3,
            hold: Hold::Pause,
        };
        assert_eq!(call(&paused), Some(&pause));
        assert_eq!(press(&mut app, KeyCode::Char(' ')), [], "one at a time");
        app.update(Msg::Board(BoardMsg::Held(Ok((3, WorkflowStatus::Paused)))));
        assert_eq!(
            said(&app),
            Some(("workflow run #3 paused: it starts no step more", false))
        );

        working(&mut app, WorkflowStatus::Paused, true);
        assert!(
            hint_line(&app).contains("space go on"),
            "{}",
            hint_line(&app)
        );
        let resume = BoardCall::Hold {
            run: 3,
            hold: Hold::Resume,
        };
        assert_eq!(call(&press(&mut app, KeyCode::Char(' '))), Some(&resume));
        let why = "workflow run #3 is running; only a paused one can be resumed";
        app.update(Msg::Board(BoardMsg::Held(Err(why.into()))));
        assert_eq!(said(&app), Some((why, true)));

        // At a gate: only your answer in Waiting moves it.
        working(&mut app, WorkflowStatus::WaitingGate, false);
        assert!(!hint_line(&app).contains("space"), "{}", hint_line(&app));
        assert_eq!(press(&mut app, KeyCode::Char(' ')), []);
        assert_eq!(
            said(&app),
            Some((
                "workflow run #3 waits for your OK at a gate: answer it in Waiting",
                true
            ))
        );

        // A step paused it: it asks you, and a key pressed in passing
        // doesn't give its steps their attempts again.
        working(&mut app, WorkflowStatus::Paused, false);
        assert!(!hint_line(&app).contains("space"), "{}", hint_line(&app));
        assert_eq!(press(&mut app, KeyCode::Char(' ')), []);
        let (text, refused) = said(&app).expect("said why");
        assert!(text.starts_with("workflow run #3 asks you"), "{text}");
        assert!(refused);
    }

    #[test]
    fn slash_workflow_names_a_cards_workflow_and_starts_nothing() {
        let mut app = on_board();
        app.update(Msg::Board(BoardMsg::Workflows(workflows())));
        let labels = |items: Vec<crate::tui::completion::Item>| -> Vec<String> {
            items.into_iter().map(|i| i.label).collect()
        };
        let cards_offered = labels(crate::tui::board::workflow_words(&app, &[]));
        assert!(
            cards_offered.contains(&"#64".to_string()),
            "{cards_offered:?}"
        );
        assert!(
            !cards_offered.contains(&"#58".to_string()),
            "done: {cards_offered:?}"
        );
        assert_eq!(
            labels(crate::tui::board::workflow_words(&app, &["64"])),
            ["feature", "none"],
            "only workflows for cards"
        );

        press(&mut app, KeyCode::Char('/'));
        type_text(&mut app, "workflow #64 feature");
        let named = press(&mut app, KeyCode::Enter);
        assert_eq!((app.screen, app.board.open), (Screen::Board, Some(64)));
        let edit = match named.last() {
            Some(Effect::Request(Request::Board(BoardCall::Edit(edit)))) => edit.clone(),
            other => panic!("no edit: {other:?}"),
        };
        assert_eq!(
            (edit.number, edit.workflow, edit.assignee),
            (64, Some(Set::To("feature".into())), None)
        );
        // One change at a time: the next waits for forged's answer, and so
        // do the keys that would change something.
        let notes = app.entries().len();
        press(&mut app, KeyCode::Char('/'));
        type_text(&mut app, "workflow 61 feature");
        assert_eq!(press(&mut app, KeyCode::Enter), []);
        let waits = app.entries().last().map(|e| e.text.clone());
        assert!(waits.is_some_and(|said| said.starts_with("the board waits")));
        app.show(Screen::Board, Focus::Within);
        for key in ['c', ' '] {
            assert_eq!(press(&mut app, KeyCode::Char(key)), [], "{key}");
        }
        assert_eq!(app.board.prompt, None);
        let named = card(64, CardColumn::Backlog, "Keys");
        app.update(Msg::Board(BoardMsg::Changed(Ok(Box::new(named)))));
        assert_eq!(said(&app), Some(("#64 · backlog", false)));
        assert_eq!(app.entries().len(), notes + 1, "said on the board alone");

        press(&mut app, KeyCode::Char('/'));
        type_text(&mut app, "workflow 64 none");
        let cleared = press(&mut app, KeyCode::Enter);
        assert!(matches!(
            cleared.last(),
            Some(Effect::Request(Request::Board(BoardCall::Edit(e)))) if e.workflow == Some(Set::Clear)
        ));
        // Refused, the keys stay on the card and the board says why.
        let why = "card #64 changed since you saw it; look again";
        app.update(Msg::Board(BoardMsg::Changed(Err(why.into()))));
        assert_eq!(said(&app), Some((why, true)));
        assert_eq!(app.board.current().map(|c| c.number), Some(64));
        // A card that isn't on the board is refused for itself, not because
        // a change waits.
        press(&mut app, KeyCode::Char('/'));
        type_text(&mut app, "workflow 99 feature");
        assert_eq!(press(&mut app, KeyCode::Enter), []);
        assert_eq!(app.board.awaiting, None, "nothing waits");
        let refused = app.entries().last().map(|e| e.text.clone());
        let none = "there's no card #99 on the board";
        assert_eq!(refused.as_deref(), Some(none));
    }

    #[test]
    fn o_opens_the_cards_run_and_ctrl_c_stops_it() {
        let mut app = on_board();
        app.update(Msg::Runs(vec![
            run(151, "all", RunStatus::Completed),
            run(152, "@developer", RunStatus::Running),
        ]));
        press(&mut app, KeyCode::Char('o'));
        assert_eq!(app.screen, Screen::Board, "#64 has no run");
        assert!(app.board.notice.as_ref().is_some_and(|n| n.refused));
        press(&mut app, KeyCode::Char('l'));
        press(&mut app, KeyCode::Char('l'));
        assert_eq!(ctrl(&mut app, 'c'), [Effect::Request(Request::Cancel(152))]);
        let opened = press(&mut app, KeyCode::Char('o'));
        assert_eq!(
            (app.screen, app.factory.part, app.run_cursor),
            (Screen::Factory, Part::Runs, 1)
        );
        // Shown as any screen is, the runs load; then the run's steps.
        assert_eq!(
            opened,
            [
                Effect::Request(Request::LoadRuns),
                Effect::Request(Request::LoadRun(152))
            ]
        );

        // A run that ended isn't stopped.
        app.show(Screen::Board, Focus::Within);
        let mut ended = cards();
        ended.cards[3] = running(
            card(61, CardColumn::InProgress, "Export"),
            152,
            RunStatus::Completed,
        );
        app.update(Msg::Board(BoardMsg::Loaded(ended)));
        assert_eq!(ctrl(&mut app, 'c'), []);
    }
}
