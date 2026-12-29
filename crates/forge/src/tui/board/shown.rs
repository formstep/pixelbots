//! Which board is loaded (spec §10.1): a project's, or the one of every
//! project's cards, whose names the lead's chat knows. `crate::tui::picked`
//! says which.

use super::{Board, BoardCall, Kept, Since};
use forge_proto::{BoardInfo, CardInfo};

impl Board {
    /// Show the board of `picked`, a project or `all`, as it was if you've
    /// been there; [`load`](Self::load) asks for it as it is.
    pub fn show(&mut self, picked: &str) {
        if self.picked == picked {
            return;
        }
        self.leave_cards();
        if let Some(kept) = self.kept.remove(picked) {
            (self.column, self.selected) = (kept.column, kept.selected);
            self.info = Some(kept.info);
        }
        self.turn_to(picked);
    }

    /// Whether card `number` was on the shown board and isn't any more.
    pub fn is_gone(&self, number: u64) -> bool {
        self.since == Since::Loaded && self.among_shown(number).is_none()
    }

    /// Show the board of `picked` once it's loaded, and until then the one
    /// before, whose cards you may be on: what there is to show changed, and
    /// you didn't go anywhere.
    pub fn turn_to(&mut self, picked: &str) {
        if self.picked == picked {
            return;
        }
        self.picked = picked.into();
        (self.since, self.failed) = (Since::TurnedTo, None);
    }

    /// Ask for the board that's shown, unless it was asked for since it was
    /// turned to.
    pub fn load(&mut self) -> Vec<BoardCall> {
        if self.visited && self.since == Since::TurnedTo {
            self.reload()
        } else {
            Vec::new()
        }
    }

    /// The project card `number` is in, if there's such a card.
    pub fn project_of(&self, number: u64) -> Option<&str> {
        let elsewhere = || {
            let its = self.boards.iter().find(|b| b.numbers.contains(&number));
            its.map(|b| b.project.as_str())
        };
        let card = self.card(number).map(|card| card.project.as_str());
        card.or_else(elsewhere)
    }

    /// Whether `info` is the board to show, and not one you stepped past
    /// before it came.
    pub(super) fn wants(&self, info: &BoardInfo) -> bool {
        self.picked == info.project
    }

    /// Whether the board to show is the one that's shown, as it was loaded
    /// last.
    pub fn is_here(&self) -> bool {
        self.info.as_ref().is_some_and(|info| self.wants(info))
    }

    /// Card `number`, if it's among those on the shown board.
    pub(super) fn among_shown(&self, number: u64) -> Option<&CardInfo> {
        let cards = self.info.iter().flat_map(|board| &board.cards);
        cards.into_iter().find(|card| card.number == number)
    }

    /// Nothing of the board before stays on screen or under the keys: it's
    /// kept for when you're back.
    fn leave_cards(&mut self) {
        let (column, selected) = (self.column, self.selected);
        if let Some(info) = self.info.take() {
            let kept = Kept {
                info,
                column,
                selected,
            };
            self.kept.insert(kept.info.project.clone(), kept);
        }
        (self.column, self.selected) = (0, None);
        self.open = None;
        self.detail = None;
        self.place = None;
        self.notice = None;
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::tui::board::BoardMsg;
    use crate::tui::board::tests::board;
    use forge_proto::{BoardSummary, CardColumn, ColumnCount};

    fn summary(project: &str, backlog: u64, done: u64) -> BoardSummary {
        BoardSummary {
            project: project.into(),
            cards: [backlog, 0, 0, 0, done]
                .into_iter()
                .zip(CardColumn::ALL)
                .map(|(cards, column)| ColumnCount {
                    column: (*column).into(),
                    cards,
                })
                .collect(),
            numbers: Vec::new(),
        }
    }

    /// Three projects' boards, `docs` the main one's.
    pub(crate) fn boards() -> Vec<BoardSummary> {
        vec![
            summary("docs", 0, 0),
            summary("shop", 4, 1),
            summary("web", 2, 1),
        ]
    }

    fn on_all() -> Board {
        let mut b = Board::default();
        b.visit();
        b.take(BoardMsg::Loaded(board()));
        b.take(BoardMsg::Boards(boards()));
        b
    }

    fn of(project: &str) -> BoardInfo {
        BoardInfo {
            project: project.into(),
            ..board()
        }
    }

    #[test]
    fn picking_leaves_the_card_you_were_on_and_what_was_said_of_it() {
        let mut b = on_all();
        b.pick(58);
        b.open = Some(58);
        b.notice = Some(crate::tui::board::Notice::news("moved".into()));
        b.show("all");
        assert_eq!(b.load(), [], "it's here");
        assert_eq!(b.open, Some(58));
        let load = BoardCall::Load("web".into());
        b.show("web");
        assert_eq!(b.load(), [load, BoardCall::Boards]);
        assert_eq!(b.load(), [], "once");
        assert!(b.info.is_none() && b.current().is_none() && b.notice.is_none());
        assert_eq!((b.column, b.open, b.selected), (0, None, None));
    }

    #[test]
    fn a_board_you_stepped_past_isnt_shown_when_it_comes() {
        let mut b = on_all();
        b.show("web");
        b.show("docs");
        b.take(BoardMsg::Loaded(of("web")));
        assert!(b.info.is_none(), "docs is on its way");
        b.take(BoardMsg::Loaded(of("docs")));
        assert_eq!(b.info.as_ref().unwrap().project, "docs");
    }

    #[test]
    fn the_picked_board_stays_whatever_happens() {
        let mut b = on_all();
        b.show("web");
        let kept = [BoardCall::Load("web".into()), BoardCall::Boards];
        for kind in ["card.moved", "project.made", "project.changed"] {
            let event = forge_proto::EventRecord {
                seq: 1,
                factory: "acme".into(),
                ts_ms: 0,
                kind: kind.into(),
                subject: "factory".into(),
                data: serde_json::Value::Null,
            };
            assert_eq!(b.heard(&event), kept, "{kind}");
        }
    }

    /// The answer to a change made before you went on is told, and takes the
    /// keys to no card that isn't here.
    #[test]
    fn a_change_answered_on_another_board_leaves_the_keys_where_they_are() {
        let mut b = on_all();
        b.awaiting = true;
        b.show("web");
        let mut web = of("web");
        web.cards.retain(|card| card.number != 61);
        b.take(BoardMsg::Loaded(web));
        b.pick(63);
        let at = (b.column, b.selected);
        let changed = board().cards.into_iter().find(|card| card.number == 61);
        b.changed(Ok(Box::new(changed.expect("#61"))));
        assert_eq!((b.column, b.selected), at);
        assert!(!b.awaiting && b.notice.is_some());
    }
}
