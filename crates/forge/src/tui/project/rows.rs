//! What a project's list holds, and what of it gives way where there's no
//! room (spec §17.2): first a card's second row, then the backlog and what's
//! done are cut and count their rest, then the blank rows go; after that the
//! list scrolls. Ready, in progress and review are never cut: that's the work
//! that goes on.

use super::{App, Group, Lit};
use crate::tui::panes::LIST_FROM;
use crate::tui::view;
use forge_proto::{CardColumn, CardInfo, ColumnInfo};

/// The narrowest list whose cards have a second row, for who's on them.
const TWO_ROWS_FROM: u16 = 40;
/// The cards a cut column keeps, and those it keeps on a tall screen.
const CUT_TO: usize = 3;
const CUT_TO_ON_TALL: usize = 5;

/// A line of the list under the project's name.
#[derive(Debug, Clone, PartialEq)]
pub enum Line<'a> {
    /// A column's heading, with how many cards it has.
    Column(&'a ColumnInfo, usize),
    Card(&'a CardInfo),
    /// The rest of a group that is cut, which this line counts.
    More(Group, Vec<&'a CardInfo>),
}

impl Line<'_> {
    /// What's lit where this is; none on a heading.
    pub fn lit(&self) -> Option<Lit> {
        match self {
            Self::Column(..) => None,
            Self::Card(card) => Some(Lit::Card(card.number)),
            Self::More(group, _) => Some(Lit::More(group.clone())),
        }
    }
}

/// How the lines stand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spacing {
    /// Two rows for each card, a blank one between them and the columns.
    TwoRows,
    /// A blank row before each column.
    Blanks,
    Close,
}

/// The list as it fits its room.
#[derive(Debug, Clone, PartialEq)]
pub struct Listing<'a> {
    pub lines: Vec<Line<'a>>,
    pub spacing: Spacing,
    /// The blank rows over the project's name.
    pub pad: usize,
}

impl<'a> Listing<'a> {
    /// The open project's list in `width` columns and `height` rows, those
    /// that what you write takes included.
    pub(super) fn of(app: &'a App, width: u16, height: u16) -> Self {
        let roomy = view::is_roomy(height);
        let most = if roomy { CUT_TO_ON_TALL } else { CUT_TO };
        let whole = || lines(app, usize::MAX);
        let two_rows = (width >= TWO_ROWS_FROM).then_some(Spacing::TwoRows);
        // Under a header that fills the screen, no blank row is over the name.
        let wide = app.panes.width >= LIST_FROM;
        let pad = |spacing| usize::from(roomy || (wide && spacing != Spacing::Close));
        let listing = |lines, spacing| Self {
            lines,
            spacing,
            pad: pad(spacing),
        };
        let fitting = two_rows
            .into_iter()
            .chain([Spacing::Blanks])
            .map(|spacing| listing(whole(), spacing))
            .chain([listing(lines(app, most), Spacing::Blanks)]);
        let height = usize::from(height);
        fitting
            .into_iter()
            .find(|listing| listing.height() <= height)
            .unwrap_or_else(|| listing(lines(app, most), Spacing::Close))
    }

    /// The rows it takes, with those of the name.
    fn height(&self) -> usize {
        let lines = 0..self.lines.len();
        self.pad + 1 + lines.map(|at| self.rows_of(at)).sum::<usize>()
    }

    /// The rows line `at` takes, with the blank one before it.
    fn rows_of(&self, at: usize) -> usize {
        let own = match (&self.lines[at], self.spacing) {
            (Line::Card(_), Spacing::TwoRows) => 2,
            _ => 1,
        };
        own + usize::from(self.blank_before(at))
    }

    /// Whether a blank row stands before line `at`: over each heading, and
    /// between two cards of two rows.
    pub fn blank_before(&self, at: usize) -> bool {
        match (&self.lines[at], self.spacing) {
            (_, Spacing::Close) => false,
            (Line::Column(..), _) => true,
            (_, Spacing::Blanks) => false,
            (_, Spacing::TwoRows) => {
                let before = at.checked_sub(1).map(|before| &self.lines[before]);
                matches!(before, Some(Line::Card(_)))
            }
        }
    }

    /// Everything that can be lit, from the project's name down.
    pub fn lit_rows(&self) -> impl Iterator<Item = Lit> {
        let lines = self.lines.iter().filter_map(Line::lit);
        std::iter::once(Lit::Name).chain(lines)
    }

    /// The group whose counting line stands for card `number`.
    pub(super) fn group_hiding(&self, number: u64) -> Option<&Group> {
        self.lines.iter().find_map(|line| match line {
            Line::More(group, cards) => {
                let hides = cards.iter().any(|card| card.number == number);
                hides.then_some(group)
            }
            Line::Column(..) | Line::Card(_) => None,
        })
    }
}

/// The first `most` of a group's `items`, and the rest, for a line that counts
/// them. One alone is never hidden behind a line that takes as much room as it
/// would.
fn cut<T>(mut items: Vec<T>, most: usize) -> (Vec<T>, Vec<T>) {
    let fits = items.len() <= most.saturating_add(1);
    let rest = items.split_off(if fits { items.len() } else { most });
    (items, rest)
}

/// The columns and their cards, the backlog and what's done cut to `most` of
/// them unless you asked for their rest.
fn lines(app: &App, most: usize) -> Vec<Line<'_>> {
    let mut lines = Vec::new();
    for (at, column) in app.board.columns().iter().enumerate() {
        let column = &column.column;
        let mut cards = app.board.cards_in(at);
        // A card comes last into a column: what was done last is there.
        if column.acts_as == CardColumn::Done {
            cards.reverse();
        }
        lines.push(Line::Column(column, cards.len()));
        let group = Group::Column(column.id.clone());
        let gives_way = matches!(column.acts_as, CardColumn::Backlog | CardColumn::Done);
        let whole = !gives_way || app.is_opened(&group);
        let (cards, rest) = cut(cards, if whole { usize::MAX } else { most });
        lines.extend(cards.into_iter().map(Line::Card));
        if !rest.is_empty() {
            lines.push(Line::More(group, rest));
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::cut;

    #[test]
    fn a_long_group_is_cut_and_one_item_alone_is_never_the_rest() {
        let of = |len: usize, most| {
            let (kept, rest) = cut((1..=len).collect(), most);
            (kept.len(), rest)
        };
        assert_eq!(of(0, 3), (0, vec![]));
        assert_eq!(of(3, 3), (3, vec![]));
        assert_eq!(of(4, 3), (4, vec![]), "a line for one takes its room");
        assert_eq!(of(6, 3), (3, vec![4, 5, 6]));
        assert_eq!(of(6, usize::MAX), (6, vec![]));
    }
}
