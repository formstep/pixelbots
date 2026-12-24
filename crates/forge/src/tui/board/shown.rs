//! Which of the factory's boards the screen shows (spec §10.1): each linked
//! project has one. It's the default project's until you step to another,
//! which stays until you step on, unlink it or make another project the
//! default.

use super::{Board, BoardCall};
use forge_proto::{BoardInfo, BoardSummary};

impl Board {
    /// The other linked projects' boards, in forged's order, and how many
    /// cards each has.
    pub fn others(&self) -> impl Iterator<Item = (&str, u64)> {
        let shown = self.project();
        self.linked()
            .filter(move |(project, _)| Some(*project) != shown)
    }

    /// Whether there's another board to step to.
    pub fn has_others(&self) -> bool {
        self.others().next().is_some()
    }

    /// Each linked project's board, and how many cards it has.
    fn linked(&self) -> impl Iterator<Item = (&str, u64)> {
        self.boards
            .iter()
            .filter(|b| b.linked)
            .filter_map(|b| Some((b.project.as_deref()?, b.total())))
    }

    /// The project whose board is shown, or loading.
    pub fn project(&self) -> Option<&str> {
        self.picked
            .as_deref()
            .or_else(|| self.info.as_ref()?.project.as_deref())
    }

    /// Where the shown board is among them, from one, and how many there are.
    pub fn place(&self) -> Option<(usize, usize)> {
        let at = self.linked().position(|(p, _)| Some(p) == self.project())?;
        Some((at + 1, self.linked().count()))
    }

    /// Show the next board (`1`) or the one before (`-1`), around the ends.
    /// A change on its way keeps the board it was made on.
    pub fn step_board(&mut self, by: isize) -> Vec<BoardCall> {
        let boards: Vec<String> = self.linked().map(|(p, _)| p.to_string()).collect();
        if self.awaiting.is_some() || !self.has_others() {
            return Vec::new();
        }
        let at = self.place().map_or(0, |(at, _)| at - 1);
        let to = (at.cast_signed() + by).rem_euclid(boards.len().cast_signed());
        self.show_project(&boards[to.cast_unsigned()])
    }

    /// Show the board of `project`, if it's linked. A change on its way
    /// keeps the board it was made on.
    pub fn show_project(&mut self, project: &str) -> Vec<BoardCall> {
        if self.awaiting.is_some() || !self.linked().any(|(p, _)| p == project) {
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
        let other = |b: &&BoardSummary| {
            b.linked && b.numbers.contains(&number) && b.project.as_deref() != shown
        };
        self.boards.iter().find(other)?.project.as_deref()
    }

    /// Another project is the default now, or the one you stepped to is
    /// unlinked: the board shows the default's.
    pub(super) fn follow_default(&mut self) {
        if self.picked.take().is_some() {
            self.leave_cards();
        }
    }

    /// Whether `info` is the board to show, and not one you stepped past
    /// before it came.
    pub(super) fn wants(&self, info: &BoardInfo) -> bool {
        self.picked.is_none() || self.picked == info.project
    }

    /// Nothing of the board before stays on screen or under the keys.
    fn leave_cards(&mut self) {
        self.info = None;
        self.selected = None;
        self.column = 0;
        self.open = None;
        self.detail = None;
        self.notice = None;
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::tui::board::tests::board;
    use crate::tui::board::{Awaiting, BoardMsg};
    use forge_proto::{CardColumn, ColumnCount, EventRecord};

    fn summary(project: Option<&str>, linked: bool, backlog: u64, done: u64) -> BoardSummary {
        BoardSummary {
            project: project.map(Into::into),
            linked,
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

    /// Three boards to step through, and two that aren't: the factory's own
    /// and that of a project that isn't linked here.
    pub(crate) fn boards() -> Vec<BoardSummary> {
        vec![
            summary(None, true, 1, 0),
            summary(Some("docs"), true, 0, 0),
            summary(Some("gone"), false, 4, 0),
            summary(Some("shop"), true, 4, 1),
            summary(Some("web"), true, 2, 1),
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
            project: Some(project.into()),
            ..board()
        }
    }

    #[test]
    fn it_steps_through_the_linked_projects_and_around() {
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
        assert_eq!(b.info.as_ref().unwrap().project.as_deref(), Some("docs"));
    }

    #[test]
    fn there_is_nowhere_to_step_with_one_board_or_a_change_on_its_way() {
        let mut b = Board::default();
        b.take(BoardMsg::Loaded(board()));
        assert_eq!(b.step_board(1), [], "not listed yet");
        b.take(BoardMsg::Boards(vec![summary(Some("shop"), true, 5, 0)]));
        assert_eq!(b.step_board(1), [], "the only one");
        let mut b = on_shop();
        b.awaiting = Some(Awaiting::Change);
        assert_eq!(b.step_board(1), []);
        assert_eq!(b.project(), Some("shop"));
    }

    #[test]
    fn another_default_project_is_shown_and_other_events_keep_your_pick() {
        let about = |kind: &str, data: serde_json::Value| EventRecord {
            seq: 1,
            factory: "acme".into(),
            ts_ms: 0,
            kind: kind.into(),
            subject: "factory".into(),
            data,
        };
        let event = |kind: &str| about(kind, serde_json::Value::Null);
        let unlinked = |project: &str| {
            about(
                "project.unlinked",
                serde_json::json!({ "project": project }),
            )
        };
        let mut b = on_shop();
        b.visit();
        b.step_board(1);
        let kept = [BoardCall::Load(Some("web".into())), BoardCall::Boards];
        assert_eq!(b.heard(&event("card.moved")), kept);
        assert_eq!(b.heard(&unlinked("docs")), kept, "another board is gone");
        let followed = [BoardCall::Load(None), BoardCall::Boards];
        assert_eq!(b.heard(&event("project.default_set")), followed);
        b.take(BoardMsg::Loaded(of("docs")));
        assert_eq!(b.project(), Some("docs"));

        b.step_board(1);
        assert_eq!(b.project(), Some("shop"));
        assert_eq!(
            b.heard(&unlinked("shop")),
            followed,
            "the one shown is gone"
        );
        assert_eq!(b.heard(&unlinked("web")), followed);
    }
}
