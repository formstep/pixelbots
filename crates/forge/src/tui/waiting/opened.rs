//! What the wheel opened on Waiting (spec §17.3), beside what's lit. It opens
//! the next item that isn't whole and lights none, so what the keys act on
//! never changes under your hand. The lit one takes its keys only while it's
//! whole in view: pressed before that, one of them only brings it back.

use crate::tui::app::{App, Screen};
use crate::tui::view;
use crate::tui::waiting::Item;

impl App {
    /// The item Waiting's page is laid out around: the one the wheel opened
    /// while it's there, else the lit one.
    pub fn waiting_opened(&self) -> Option<Item> {
        let opened = self.waiting_at.opened;
        let opened = opened.filter(|item| self.waiting_items().contains(item));
        opened.or_else(|| self.waiting_selected())
    }

    /// Whether the lit item is whole in view, and so takes keys.
    pub fn lit_is_whole(&self) -> bool {
        // The page is laid out around it, unless the wheel opened another.
        self.waiting_opened() == self.waiting_selected() || view::waiting_lit_is_whole(self)
    }

    /// The wheel over Waiting: each notch opens the next item that way that
    /// isn't whole, and does nothing once all of them are.
    pub(in crate::tui) fn wheel_waiting(&mut self, by: isize) {
        for _ in 0..by.unsigned_abs() {
            let Some(next) = view::waiting_next_folded(self, by > 0) else {
                break;
            };
            self.waiting_at.opened = Some(next);
            if !self.lit_is_whole() {
                self.unseen();
            }
        }
    }

    /// The page is laid out around the lit item again. Whether it wasn't
    /// whole in view until now: then it settles anew before it takes a key.
    pub(in crate::tui) fn back_to_the_lit(&mut self) -> bool {
        let folded = self.screen == Screen::Waiting && !self.lit_is_whole();
        self.waiting_at.opened = None;
        if folded {
            self.unseen();
        }
        folded
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::app::{Effect, Focus, Msg, Request};
    use crate::tui::keys::asks::tests::{ask, settle};
    use crate::tui::keys::tests::{ctrl, hint_line, press, run, with_bots};
    use crate::tui::stands;
    use crate::tui::view::tests::screen;
    use crate::tui::wheel::Turn;
    use forge_proto::{ApprovalInfo, GrantScope, RunStatus, WaitReason};
    use ratatui::crossterm::event::KeyCode;
    use ratatui::layout::Position;
    use std::time::Instant;

    /// Asks to run a test, one for each of `ids`, the first the oldest.
    fn asks(ids: impl IntoIterator<Item = u64>) -> Vec<ApprovalInfo> {
        let asked = ids.into_iter().map(|id| ApprovalInfo {
            created_at_ms: i64::try_from(id).expect("few"),
            ..ask(id, "shop", &format!("cargo test {id}"), &["cargo test …"])
        });
        asked.collect()
    }

    /// Waiting with `asks`, the keys on the oldest and settled there, in a
    /// terminal with room for one of them whole.
    fn waiting(asks: Vec<ApprovalInfo>) -> App {
        let mut app = with_bots();
        app.update(Msg::Resized {
            width: 80,
            height: 24,
        });
        app.update(Msg::Asks(asks));
        app.open_waiting();
        drawn(&mut app);
        settle(&mut app);
        app
    }

    fn drawn(app: &mut App) -> String {
        app.drawn(Instant::now());
        screen(app, app.panes.width, app.panes.height)
    }

    fn turn(app: &mut App, notches: isize) {
        let at = Position::new(app.panes.width / 2, 8);
        assert_eq!(app.wheel(Turn { at, notches }), []);
    }

    fn lit(app: &App) -> Option<Item> {
        app.waiting_selected()
    }

    fn allowed(id: u64) -> [Effect; 1] {
        [Effect::Request(Request::Resolve {
            id,
            answer: GrantScope::Once,
            command: None,
        })]
    }

    /// The point of it: whatever stands under your eyes once the wheel has
    /// turned, a key answers the ask that was lit all along, and that only
    /// once it's been in view for a moment.
    #[test]
    fn a_key_after_the_wheel_answers_no_other_ask() {
        for seen in [false, true] {
            let mut app = waiting(asks(1..=4));
            turn(&mut app, 1);
            if seen {
                let shown = drawn(&mut app);
                assert!(shown.contains("$ cargo test 2"), "{shown}");
                assert!(!shown.contains("$ cargo test 1"), "{shown}");
            }
            assert_eq!(lit(&app), Some(Item::Ask(1)));
            for _ in 0..2 {
                assert_eq!(press(&mut app, KeyCode::Char('1')), [], "{seen}");
                assert_eq!(app.waiting_opened(), Some(Item::Ask(1)), "it's back");
            }
            let shown = drawn(&mut app);
            assert!(shown.contains("$ cargo test 1"), "{shown}");
            assert_eq!(press(&mut app, KeyCode::Char('1')), [], "just now");
            settle(&mut app);
            assert_eq!(press(&mut app, KeyCode::Char('1')), allowed(1));
        }
    }

    /// Turned away and back it's whole again, but only just.
    #[test]
    fn an_ask_the_wheel_brings_back_settles_anew() {
        let mut app = waiting(asks(1..=4));
        turn(&mut app, 1);
        turn(&mut app, -1);
        assert!(app.lit_is_whole());
        assert_eq!(press(&mut app, KeyCode::Char('1')), []);
        drawn(&mut app);
        assert_eq!(press(&mut app, KeyCode::Char('1')), []);
    }

    #[test]
    fn each_notch_opens_the_next_that_isnt_whole_as_far_as_there_is_one() {
        let mut app = waiting(asks(1..=4));
        for (notches, opened) in [(1, 2), (1, 3), (5, 4), (-2, 2), (-9, 1)] {
            turn(&mut app, notches);
            let shown = drawn(&mut app);
            assert_eq!(app.waiting_opened(), Some(Item::Ask(opened)));
            assert!(shown.contains(&format!("$ cargo test {opened}")), "{shown}");
            assert_eq!(lit(&app), Some(Item::Ask(1)));
        }
    }

    /// Where all of them are whole, and where there's one, it turns nothing.
    #[test]
    fn with_every_ask_whole_the_wheel_does_nothing() {
        for (number, height) in [(3, 60), (1, 20)] {
            let mut app = waiting(asks(1..=number));
            app.update(Msg::Resized { width: 80, height });
            let before = drawn(&mut app);
            settle(&mut app);
            turn(&mut app, 2);
            assert_eq!(drawn(&mut app), before);
            assert_eq!(press(&mut app, KeyCode::Char('1')), allowed(1));
        }
    }

    /// `↑`/`↓` go on from the lit one, not from what the wheel opened.
    #[test]
    fn the_arrows_light_the_neighbour_of_the_lit_ask() {
        let mut app = waiting(asks(1..=5));
        turn(&mut app, 3);
        press(&mut app, KeyCode::Down);
        assert_eq!(lit(&app), Some(Item::Ask(2)));
        assert_eq!(app.waiting_opened(), Some(Item::Ask(2)));
    }

    /// `⏎` opens no card you don't see, and the footer says what it does.
    #[test]
    fn enter_brings_the_lit_ask_back_before_it_opens_where_it_arose() {
        let mut on_a_card = asks(1..=4);
        on_a_card[0].channel = Some("#61".into());
        for (asks, back) in [(on_a_card, "#61"), (asks(1..=4), "the ask")] {
            let mut app = waiting(asks);
            crate::tui::board::tests::arrives(&mut app, crate::tui::board::tests::board());
            turn(&mut app, 1);
            let line = hint_line(&app);
            assert!(line.contains(&format!("⏎ back to {back} · ")), "{line}");
            assert!(!line.contains("answer"), "{line}");
            assert_eq!(press(&mut app, KeyCode::Enter), []);
            assert_eq!(app.screen, Screen::Waiting);
            let line = hint_line(&app);
            assert!(line.contains("answer · ⏎ open "), "{line}");
        }
    }

    /// What's opened is held by the item, as what's lit is.
    #[test]
    fn an_ask_that_goes_moves_neither_the_other() {
        let mut app = waiting(asks(1..=5));
        turn(&mut app, 2);
        app.update(Msg::Asks(asks([1, 3, 4, 5])));
        assert_eq!(app.waiting_opened(), Some(Item::Ask(3)));
        assert_eq!(lit(&app), Some(Item::Ask(1)));
        // One goes or comes before both, and the lit one stays lit.
        press(&mut app, KeyCode::Down);
        turn(&mut app, 1);
        for ids in [vec![3, 4, 5], vec![2, 3, 4, 5]] {
            app.update(Msg::Asks(asks(ids)));
            assert_eq!(lit(&app), Some(Item::Ask(3)));
            assert_eq!(app.waiting_opened(), Some(Item::Ask(4)));
        }
        // The lit one goes: the next is lit, and the page stays.
        app.update(Msg::Asks(asks([2, 4, 5])));
        assert_eq!(lit(&app), Some(Item::Ask(4)));
        assert_eq!(app.waiting_opened(), Some(Item::Ask(4)));
        // The opened one goes: the page is the lit one's again, which waits
        // before it takes a key.
        turn(&mut app, 1);
        assert_eq!(app.waiting_opened(), Some(Item::Ask(5)));
        app.update(Msg::Asks(asks([2, 4])));
        assert_eq!(app.waiting_opened(), Some(Item::Ask(4)));
        drawn(&mut app);
        assert_eq!(press(&mut app, KeyCode::Char('1')), []);
        settle(&mut app);
        assert_eq!(press(&mut app, KeyCode::Char('1')), allowed(4));
    }

    /// The keys of a run that waits are brought back first too, `^c` among
    /// them.
    #[test]
    fn no_key_acts_on_a_run_out_of_view() {
        let mut waits = run(9, "all", RunStatus::Waiting);
        waits.updated_at_ms = 0;
        for (status, reason, key) in [
            (RunStatus::Interrupted, None, 'r'),
            (RunStatus::Interrupted, None, 'd'),
            (RunStatus::Waiting, Some(WaitReason::Start), 'c'),
        ] {
            let mut app = waiting(asks(1..=3));
            stands::now(&mut waits, status, reason);
            app.update(Msg::Runs(vec![waits.clone()]));
            app.pick_item(app.waiting_items()[0]);
            drawn(&mut app);
            turn(&mut app, 2);
            assert!(!app.lit_is_whole());
            let pressed = |app: &mut App| match key {
                'c' => ctrl(app, 'c'),
                key => press(app, KeyCode::Char(key)),
            };
            for _ in 0..2 {
                assert_eq!(pressed(&mut app), [], "{key}");
                assert!(app.dialog.is_none(), "{key}: only just back");
            }
            settle(&mut app);
            let acts = pressed(&mut app);
            assert!(!acts.is_empty() || app.dialog.is_some(), "{key}");
        }
    }

    /// With the keys in the sidebar it turns the page too, and none is lit.
    #[test]
    fn it_opens_from_the_sidebar_as_well() {
        let mut app = waiting(asks(1..=6));
        app.update(Msg::Resized {
            width: 164,
            height: 30,
        });
        app.put_keys(Focus::Navigating);
        drawn(&mut app);
        turn(&mut app, 3);
        let shown = drawn(&mut app);
        assert!(!shown.contains("$ cargo test 1"), "{shown}");
        assert_eq!(lit(&app), Some(Item::Ask(1)));
    }
}
