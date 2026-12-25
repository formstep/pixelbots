//! The keys of the Board screen (spec §10.1, §17.3, mockup `Board`):
//! moving between columns and cards, and on the page of the card that's
//! open. No key moves, adds, assigns or edits a card: you ask a bot, in the
//! prompt under the page (ADR 38).

use super::Hint;
use super::hints::{ASK, TAKE_BACK, WRITE};
use super::stops::Stops;
use crate::tui::app::{App, Effect, Focus, Request, Screen};
use crate::tui::board::BoardCall;
use crate::tui::view;
use ratatui::crossterm::event::{KeyCode, KeyEvent};

impl App {
    pub(super) fn board_key(&mut self, key: KeyEvent) -> Vec<Effect> {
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
                KeyCode::Char('j') | KeyCode::Down => return self.scroll_chat(1),
                KeyCode::Char('k') | KeyCode::Up => return self.scroll_chat(-1),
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
            KeyCode::Char('p') => return self.step_board(1),
            KeyCode::Char('P') => return self.step_board(-1),
            _ => {}
        }
        Vec::new()
    }

    /// Open the page of the card the keys are on.
    pub(in crate::tui) fn open_current_card(&mut self) -> Vec<Effect> {
        let Some(n) = self.board.current().map(|c| c.number) else {
            return Vec::new();
        };
        self.board.back_to = None;
        self.enter_card(n);
        let open = Effect::Request(Request::Board(BoardCall::Open(n)));
        vec![open, Self::read_card(n)]
    }

    /// Go back from the open card to the board, the keys on the card there;
    /// whether one was open.
    pub(in crate::tui) fn close_card(&mut self) -> bool {
        self.board.back_to = None;
        let was_open = self.board.open.take().is_some();
        if was_open {
            self.board.detail = None;
            self.board.place = None;
            self.sought = None;
            self.folds.left();
            self.left_page();
            self.focus = Focus::Within;
        }
        was_open
    }

    /// The board `name`, a project's or `all`, the keys in it.
    pub(in crate::tui) fn go_to_board(&mut self, name: &str) -> Vec<Effect> {
        self.focus = Focus::Within;
        self.show_board(name)
    }

    /// The keys that act on a card, on the board and on its page alike;
    /// `None` if the key isn't one of them.
    fn card_key_on_board(&mut self, code: KeyCode) -> Option<Vec<Effect>> {
        match code {
            KeyCode::Char('o') => Some(self.open_run()),
            KeyCode::Char(' ') if self.board.awaiting => Some(Vec::new()),
            // Pauses a card's workflow run, or lets one you paused go on;
            // never one a step paused, which asks you.
            KeyCode::Char(' ') => Some(self.hold_card()),
            _ => None,
        }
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
}

/// The keys valid on the board right now.
pub fn hints(app: &App) -> Vec<Hint> {
    if app.board.open.is_some() {
        return page_hints(app);
    }
    let pairs: &[(&'static str, &'static str)] = if app.board.current().is_none() {
        &[("←/→", "column"), ASK, ("esc", "screens")]
    } else {
        &[
            ("←/→", "column"),
            ("↑/↓", "card"),
            ("⏎", "open"),
            ASK,
            // Before what opens the run, so 80 columns keep the way out.
            ("esc", "screens"),
            ("o", "open run"),
        ]
    };
    let mut hints: Vec<Hint> = pairs
        .iter()
        .filter(|(k, _)| *k != "o" || app.board.run_of().is_some())
        .map(|(k, l)| ((*k).into(), (*l).into()))
        .collect();
    if app.has_other_boards() {
        // After the arrows, which move on the one that's shown.
        let arrows = hints.iter().take_while(|(k, _)| k.contains(['→', '↓']));
        hints.insert(arrows.count(), ("p".into(), "project".into()));
    }
    if let Some(hold) = app.board.hold_hint() {
        // First of what acts on the card, where a narrow footer still shows
        // it.
        let ask = hints.iter().position(|(k, _)| *k == ASK.0);
        let at = ask.map_or(0, |i| i + 1);
        hints.insert(at, ("space".into(), hold.hint().into()));
    }
    hints
}

/// The keys on a card's page: how to move first, where there's more than
/// the screen shows.
fn page_hints(app: &App) -> Vec<Hint> {
    let mut keys: Vec<(&'static str, &'static str)> = Vec::new();
    if view::chat_scrolls(app) {
        keys.push(("↑/↓", "scroll"));
    }
    keys.push(WRITE);
    keys.extend(app.to_stop().map(|stops| match stops {
        Stops::Run(_) => ("^c", "stop"),
        Stops::RollCall(_) => ("^c", "stop reading"),
        Stops::ComingIn(_) => ("^c", TAKE_BACK),
    }));
    keys.extend(app.board.hold_hint().map(|hold| ("space", hold.hint())));
    // Until a run has started there's nothing it opens but labels.
    match app.board.open {
        Some(card) if app.has_started(card) => keys.push(("v", "steps")),
        _ if view::cuts_labels(app) => keys.push(("v", "details")),
        _ => {}
    }
    let back = app.board.back_to;
    let back = back.map_or(Screen::Board, |(screen, _)| screen);
    keys.push(("esc", back.name()));
    if app.board.run_of().is_some() {
        keys.push(("o", "open run"));
    }
    let hint = |(key, does): (&'static str, &'static str)| (key.into(), does.into());
    keys.into_iter().map(hint).collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::tui::app::{Msg, Part};
    use crate::tui::board::tests::{
        board as all_cards, card, running, shop_board as cards, workflows,
    };
    use crate::tui::board::{BoardMsg, Hold};
    use crate::tui::keys::tests::{ctrl, hint_line, press, run, type_text, with_bots};
    use crate::tui::projects::tests::{listed, project, shop};
    use forge_proto::{CardColumn, CardWorkflowRun, RunStatus, Set, WorkflowStatus};

    /// The app on the board of `shop`, one of two projects, loaded with the
    /// canvas's cards.
    pub(crate) fn on_board() -> App {
        let mut app = with_bots();
        app.update(listed(vec![shop(&["developer"]), project("web", &[])]));
        app.open("shop");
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
        assert!(hint_line(&app).contains("⏎ open"), "{}", hint_line(&app));
        assert!(!hint_line(&app).contains("open run"), "#64 has none");
        app.board.pick(61);
        assert!(hint_line(&app).contains("o open run"));
        app.board.column = 3;
        app.board.selected = None;
        assert_eq!(
            hint_line(&app),
            "←/→ column · p project · tab ask · ⇧tab hide · esc screens · / commands · ! shell"
        );
    }

    #[test]
    fn right_of_the_projects_is_the_board_and_down_steps_into_its_cards() {
        let mut app = with_bots();
        app.update(listed(vec![shop(&["developer"]), project("web", &[])]));
        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Right);
        let loads = press(&mut app, KeyCode::Right);
        assert_eq!((app.screen, app.focus), (Screen::Board, Focus::Navigating));
        let wanted = [
            BoardCall::Load("all".into()),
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
        app.update(Msg::Board(BoardMsg::Loaded(all_cards())));
        for letter in ['c', 'o', ' ', 'q'] {
            assert_eq!(press(&mut app, KeyCode::Char(letter)), [], "{letter}");
        }
        assert_eq!(app.dialog, None, "no letter acts from the header");
        press(&mut app, KeyCode::Down);
        assert_eq!(app.focus, Focus::Within);
        assert_eq!(
            hint_line(&app),
            "←/→ column · ↑/↓ card · p project · ⏎ open · tab ask · ⇧tab hide · esc screens · \
             / commands · ! shell"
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
        assert_eq!(app.screen, Screen::Projects);
    }

    #[test]
    fn p_is_named_for_what_it_steps_through_and_the_way_out_comes_before_the_run() {
        let mut app = on_board();
        app.board.pick(61);
        assert_eq!(
            hint_line(&app),
            "←/→ column · ↑/↓ card · p project · ⏎ open · tab ask · ⇧tab hide · esc screens · \
             o open run · / commands · ! shell"
        );
        app.update(listed(vec![shop(&["developer"])]));
        assert!(
            !hint_line(&app).contains("p project"),
            "nothing else to pick"
        );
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
            for letter in ['<', '>', 'a', 'c', 'e', '@'] {
                assert_eq!(press(&mut app, KeyCode::Char(letter)), [], "{letter}");
                assert_eq!((app.screen, app.focus), (Screen::Board, Focus::Within));
                assert_eq!(app.dialog, None, "{letter}");
                assert!(app.composer.is_empty(), "{letter}");
            }
            let hints = hint_line(&app);
            for gone in ["</>", "add card", "comment", "edit", "assign"] {
                assert!(!hints.contains(gone), "{gone}: {hints}");
            }
        }
    }

    #[test]
    fn enter_opens_a_card_and_esc_goes_back() {
        let mut app = on_board();
        let written = Request::LoadHistory("#64".into());
        assert_eq!(
            press(&mut app, KeyCode::Enter),
            [Request::Board(BoardCall::Open(64)), written].map(Effect::Request)
        );
        assert_eq!(app.card_page(), Some(64));
        assert!(
            hint_line(&app).starts_with("tab write · ⇧tab hide · esc board"),
            "{}",
            hint_line(&app)
        );
        press(&mut app, KeyCode::Esc);
        assert_eq!((app.board.open, app.screen), (None, Screen::Board));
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
            hint_line(&app)
                .contains("tab ask · ⇧tab hide · space pause · esc screens · o open run"),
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
        let in_chat = |app: &App| app.logs.get("shop").map_or(0, |log| log.entries.len());
        let notes = in_chat(&app);
        press(&mut app, KeyCode::Char('/'));
        type_text(&mut app, "workflow 61 feature");
        assert_eq!(press(&mut app, KeyCode::Enter), []);
        let waits = app.entries().last().map(|e| e.text.clone());
        assert!(waits.is_some_and(|said| said.starts_with("the board waits")));
        app.show(Screen::Board, Focus::Within);
        assert_eq!(press(&mut app, KeyCode::Char(' ')), []);
        let named = card(64, CardColumn::Backlog, "Keys");
        app.update(Msg::Board(BoardMsg::Changed(Ok(Box::new(named)))));
        assert_eq!(said(&app), None, "the page's facts say it");
        assert_eq!(in_chat(&app), notes + 1, "said on the board alone");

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
        assert!(!app.board.awaiting, "nothing waits");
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
