//! What the mouse does (spec §17.3): drag the divider between the sidebar
//! and the chat to resize them, turn the wheel to scroll the open
//! channel, and click a card's number in a message to open that card.
//! Nothing else: no click answers an ask, runs a command or starts a
//! bot, so a stray click never does anything you'd regret.

use super::app::{App, Effect, Screen};
use super::panes::{SIDEBAR_MAX, SIDEBAR_MIN};
use ratatui::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};

/// Lines one notch of the wheel scrolls.
const NOTCH: isize = 3;
/// Lines above the screen's body: the header and its rule. As many are
/// below it: the footer and its rule.
const CHROME: u16 = 2;

impl App {
    pub fn mouse(&mut self, mouse: MouseEvent) -> Vec<Effect> {
        if self.screen != Screen::Chat {
            self.panes.dragging = false;
            return Vec::new();
        }
        match mouse.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                self.panes.dragging = self.on_divider(mouse);
                let link = super::view::card_at(self, mouse.column, mouse.row);
                if let Some(card) = link.filter(|_| !self.panes.dragging) {
                    return self.open_card(card);
                }
            }
            MouseEventKind::Drag(MouseButton::Left) if self.panes.dragging => {
                // The divider follows the pointer; what the terminal has
                // room for is decided when it's drawn.
                self.panes.wanted = Some(mouse.column.clamp(SIDEBAR_MIN, SIDEBAR_MAX));
            }
            MouseEventKind::Up(_) => self.panes.dragging = false,
            MouseEventKind::ScrollUp => return self.scroll_chat(-NOTCH),
            MouseEventKind::ScrollDown => return self.scroll_chat(NOTCH),
            _ => {}
        }
        Vec::new()
    }

    /// Whether the pointer is on the divider: its column or the one either
    /// side, which is easier to hit, between the header and the footer.
    fn on_divider(&self, mouse: MouseEvent) -> bool {
        let side = self.panes.sidebar();
        let body = CHROME..self.panes.height.saturating_sub(CHROME);
        side > 0 && mouse.column.abs_diff(side) <= 1 && body.contains(&mouse.row)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::tui::app::Msg;
    use ratatui::crossterm::event::KeyModifiers;

    pub(crate) fn at(kind: MouseEventKind, column: u16, row: u16) -> MouseEvent {
        MouseEvent {
            kind,
            column,
            row,
            modifiers: KeyModifiers::NONE,
        }
    }

    fn sized(width: u16, height: u16) -> App {
        let mut app = App::default();
        app.update(Msg::Resized { width, height });
        app
    }

    const DOWN: MouseEventKind = MouseEventKind::Down(MouseButton::Left);
    const DRAG: MouseEventKind = MouseEventKind::Drag(MouseButton::Left);
    const UP: MouseEventKind = MouseEventKind::Up(MouseButton::Left);

    #[test]
    fn dragging_the_divider_resizes_the_sidebar_between_its_ends() {
        let mut app = sized(120, 40);
        assert_eq!(app.panes.sidebar(), 30);
        app.mouse(at(DOWN, 30, 10));
        assert!(app.panes.dragging);
        app.mouse(at(DRAG, 38, 12));
        assert_eq!(app.panes.sidebar(), 38, "it follows the pointer");
        app.mouse(at(DRAG, 2, 12));
        assert_eq!(app.panes.sidebar(), SIDEBAR_MIN, "no narrower");
        app.mouse(at(DRAG, 119, 12));
        assert_eq!(app.panes.sidebar(), SIDEBAR_MAX, "no wider");
        app.mouse(at(DRAG, 36, 12));
        app.mouse(at(UP, 36, 12));
        assert!(!app.panes.dragging);
        app.mouse(at(DRAG, 20, 12));
        assert_eq!(app.panes.sidebar(), 36, "let go, it stays");

        app.update(Msg::Resized {
            width: 70,
            height: 24,
        });
        assert_eq!(app.panes.sidebar(), 25, "a narrow terminal gets less");
        app.update(Msg::Resized {
            width: 60,
            height: 24,
        });
        assert_eq!(app.panes.sidebar(), 0);
        app.update(Msg::Resized {
            width: 120,
            height: 40,
        });
        assert_eq!(app.panes.sidebar(), 36, "and the width is remembered");
    }

    #[test]
    fn only_the_divider_starts_a_drag() {
        let mut app = sized(120, 40);
        for (column, row) in [(10, 10), (60, 10), (30, 0), (30, 39), (33, 10)] {
            app.mouse(at(DOWN, column, row));
            assert!(!app.panes.dragging, "{column},{row}");
            app.mouse(at(DRAG, 40, 10));
            assert_eq!(app.panes.sidebar(), 30, "{column},{row}");
        }
        app.mouse(at(DOWN, 31, 10));
        assert!(app.panes.dragging, "a column beside it is near enough");
        app.mouse(at(UP, 31, 10));

        app.screen = Screen::Board;
        app.mouse(at(DOWN, 30, 10));
        app.mouse(at(DRAG, 40, 10));
        assert_eq!(app.panes.sidebar(), 30, "the board has no divider");

        let mut narrow = sized(60, 20);
        narrow.mouse(at(DOWN, 0, 10));
        assert!(!narrow.panes.dragging, "nor a terminal with no sidebar");
    }

    #[test]
    fn the_wheel_scrolls_the_channel_and_a_click_on_no_link_does_nothing() {
        use crate::tui::messages::{Place, tests::opened};
        let mut app = opened(100, (120, 40));
        app.mouse(at(MouseEventKind::ScrollUp, 60, 10));
        let up = app.place.clone();
        assert_ne!(up, Place::Newest);
        app.mouse(at(MouseEventKind::ScrollUp, 60, 10));
        app.mouse(at(MouseEventKind::ScrollDown, 60, 10));
        assert_eq!(app.place, up, "as far down as up");
        app.mouse(at(MouseEventKind::ScrollDown, 60, 10));
        app.mouse(at(MouseEventKind::ScrollDown, 60, 10));
        assert_eq!(app.place, Place::Newest);
        let before = (app.current.clone(), app.focus, app.screen);
        for kind in [DOWN, UP, MouseEventKind::Down(MouseButton::Right)] {
            assert!(app.mouse(at(kind, 5, 6)).is_empty());
        }
        assert_eq!(before, (app.current.clone(), app.focus, app.screen));
        assert!(app.composer.is_empty());
    }
}
