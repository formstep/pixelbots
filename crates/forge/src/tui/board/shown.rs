//! Which of the factory's boards the screen shows (spec §10.1): each
//! project has one. It's the main project's until you step to another.

use super::{Board, BoardCall};
use forge_proto::{BoardInfo, BoardSummary};

impl Board {
    /// The other projects' boards, in forged's order, the main one's first,
    /// and how many cards each has.
    pub fn others(&self) -> impl Iterator<Item = (&str, u64)> {
        let shown = self.project();
        let others = self.boards.iter().map(|b| (b.project.as_str(), b.total()));
        others.filter(move |(project, _)| Some(*project) != shown)
    }

    /// Whether there's another board to step to.
    pub fn has_others(&self) -> bool {
        self.others().next().is_some()
    }

    /// The project whose board is shown, or loading: the main one's is
    /// forged's first.
    pub fn project(&self) -> Option<&str> {
        let shown = self.info.as_ref().map(|b| b.project.as_str());
        let first = || self.boards.first().map(|b| b.project.as_str());
        self.picked.as_deref().or(shown).or_else(first)
    }

    /// Where the shown board is among them, from one, and how many there are.
    pub fn place(&self) -> Option<(usize, usize)> {
        let shown = self.project()?;
        let at = self.boards.iter().position(|b| b.project == shown)?;
        Some((at + 1, self.boards.len()))
    }

    /// Show the next board (`1`) or the one before (`-1`), around the ends.
    /// A change on its way keeps the board it was made on.
    pub fn step_board(&mut self, by: isize) -> Vec<BoardCall> {
        if self.awaiting || !self.has_others() {
            return Vec::new();
        }
        let at = self.place().map_or(0, |(at, _)| at - 1);
        let to = (at.cast_signed() + by).rem_euclid(self.boards.len().cast_signed());
        let project = self.boards[to.cast_unsigned()].project.clone();
        self.show_project(&project)
    }

    /// Show the board of `project`, if there is one. A change on its way
    /// keeps the board it was made on.
    pub fn show_project(&mut self, project: &str) -> Vec<BoardCall> {
        if self.awaiting || !self.boards.iter().any(|b| b.project == project) {
            return Vec::new();
        }
        self.picked = Some(project.into());
        self.leave_cards();
        self.reload()
    }

    /// The project whose board has card `number`, if that's one to step to
    /// and not the one shown.
    pub fn elsewhere(&self, number: u64) -> Option<&str> {
        if self.card(number).is_some() {
            return None;
        }
        let shown = self.project();
        let other =
            |b: &&BoardSummary| b.numbers.contains(&number) && Some(b.project.as_str()) != shown;
        self.boards.iter().find(other).map(|b| b.project.as_str())
    }

    /// Whether `info` is the board to show, and not one you stepped past
    /// before it came.
    pub(super) fn wants(&self, info: &BoardInfo) -> bool {
        self.picked.as_ref().is_none_or(|p| *p == info.project)
    }

    /// Nothing of the board before stays on screen or under the keys.
    fn leave_cards(&mut self) {
        self.info = None;
        self.selected = None;
        self.column = 0;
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
    use forge_proto::{CardColumn, ColumnCount};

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

    /// Three boards to step through, `docs` the main project's.
    pub(crate) fn boards() -> Vec<BoardSummary> {
        vec![
            summary("docs", 0, 0),
            summary("shop", 4, 1),
            summary("web", 2, 1),
        ]
    }

    fn on_shop() -> Board {
        let mut b = Board::default();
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
    fn it_steps_through_the_projects_and_around() {
        let mut b = on_shop();
        assert_eq!(b.place(), Some((2, 3)));
        assert_eq!(b.others().collect::<Vec<_>>(), [("docs", 0), ("web", 3)]);
        for (by, to) in [(1, "web"), (1, "docs"), (-1, "web"), (-1, "shop")] {
            let calls = b.step_board(by);
            let load = BoardCall::Load(Some(to.into()));
            assert_eq!(calls, [load, BoardCall::Boards]);
            assert_eq!(b.project(), Some(to));
        }
    }

    #[test]
    fn stepping_leaves_the_card_you_were_on_and_what_was_said_of_it() {
        let mut b = on_shop();
        b.pick(58);
        b.open = Some(58);
        b.notice = Some(crate::tui::board::Notice::news("moved".into()));
        b.step_board(1);
        assert!(b.info.is_none() && b.current().is_none() && b.notice.is_none());
        assert_eq!((b.column, b.open, b.selected), (0, None, None));
    }

    #[test]
    fn a_board_you_stepped_past_isnt_shown_when_it_comes() {
        let mut b = on_shop();
        b.step_board(1);
        b.step_board(1);
        b.take(BoardMsg::Loaded(of("web")));
        assert!(b.info.is_none(), "docs is on its way");
        b.take(BoardMsg::Loaded(of("docs")));
        assert_eq!(b.info.as_ref().unwrap().project, "docs");
    }

    /// The boards may be listed before the first one comes: the main
    /// project's is on its way.
    #[test]
    fn the_main_projects_board_is_the_one_that_loads_first() {
        let mut b = Board::default();
        b.take(BoardMsg::Boards(boards()));
        assert_eq!((b.project(), b.place()), (Some("docs"), Some((1, 3))));
        b.take(BoardMsg::Loaded(board()));
        assert_eq!(b.project(), Some("shop"), "what forged gave");
    }

    #[test]
    fn there_is_nowhere_to_step_with_one_board_or_a_change_on_its_way() {
        let mut b = Board::default();
        b.take(BoardMsg::Loaded(board()));
        assert_eq!(b.step_board(1), [], "not listed yet");
        b.take(BoardMsg::Boards(vec![summary("shop", 5, 0)]));
        assert_eq!(b.step_board(1), [], "the only one");
        let mut b = on_shop();
        b.awaiting = true;
        assert_eq!(b.step_board(1), []);
        assert_eq!(b.project(), Some("shop"));
    }

    #[test]
    fn the_board_you_stepped_to_stays_whatever_happens() {
        let mut b = on_shop();
        b.visit();
        b.step_board(1);
        let kept = [BoardCall::Load(Some("web".into())), BoardCall::Boards];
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
}
