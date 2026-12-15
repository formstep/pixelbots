//! The board (spec §10.1): cards in five columns, each with the one
//! responsible for it, comments and an activity trail.
//!
//! A card in Ready starts its bot. Only you put a card there (§9.3), so a
//! bot can never start work for another bot: [`check_change`] is that rule,
//! [`arrives`] and [`finishes`] say which changes may start a card, and
//! [`starts`] says whether a card in Ready starts.

use crate::Slug;

str_enum!(
    /// A board's columns, left to right.
    Column {
        Backlog => "backlog",
        Ready => "ready",
        InProgress => "in_progress",
        Review => "review",
        Done => "done",
    }
);

str_enum!(
    /// How soon a card matters.
    Priority {
        Low => "low",
        Normal => "normal",
        High => "high",
        Urgent => "urgent",
    }
);

str_enum!(
    /// What a bot may do on the board, each decided by its own rule
    /// (spec §8.1): `[permissions.board]` in `bot.toml`. A bot can't move,
    /// assign or edit a card; those are yours.
    BoardAction {
        /// Make a card, in Backlog of its run's board.
        CreateCard => "create_card",
        /// Write a comment on a card of its run's board.
        Comment => "comment",
    }
);

/// A card's due date, a day like `2026-12-15`.
pub type Due = jiff::civil::Date;

/// Read a due date written as `YYYY-MM-DD`, and nothing else.
pub fn parse_due(text: &str) -> Option<Due> {
    let digits = |r: std::ops::Range<usize>| {
        text.get(r)
            .is_some_and(|d| d.bytes().all(|b| b.is_ascii_digit()))
    };
    let shaped = text.len() == 10
        && digits(0..4)
        && digits(5..7)
        && digits(8..10)
        && text.as_bytes()[4] == b'-'
        && text.as_bytes()[7] == b'-';
    shaped.then(|| text.parse().ok()).flatten()
}

/// Who did something on the board, or is responsible for a card.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Who {
    You,
    Bot(Slug),
    /// forged itself, e.g. moving a card to In progress as it starts.
    Forge,
}

impl Who {
    /// As stored: `you`, `bot:<id>` or `forge`.
    pub fn to_text(&self) -> String {
        match self {
            Self::You => "you".into(),
            Self::Bot(id) => format!("bot:{}", id.as_str()),
            Self::Forge => "forge".into(),
        }
    }

    /// Read what [`Who::to_text`] wrote.
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "you" => Some(Self::You),
            "forge" => Some(Self::Forge),
            _ => Slug::new(text.strip_prefix("bot:")?).ok().map(Self::Bot),
        }
    }

    /// As the board shows it: `you`, the bot's id or `forge`.
    pub fn name(&self) -> &str {
        match self {
            Self::You => "you",
            Self::Bot(id) => id.as_str(),
            Self::Forge => "forge",
        }
    }

    pub fn bot(&self) -> Option<&Slug> {
        match self {
            Self::Bot(id) => Some(id),
            Self::You | Self::Forge => None,
        }
    }
}

/// What a change to a card touches, as far as the Ready rule cares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// A new card, made in this column.
    Create(Column),
    /// The card moves from one column to another.
    Move { from: Column, to: Column },
    /// The card's fields change while it's in `column`. `defines_work`:
    /// its title, description, assignee or blockers change, which is what a
    /// card in Ready starts.
    Edit { column: Column, defines_work: bool },
}

/// Why a change to a card is refused.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Refusal {
    #[error("only you put a card in Ready: a card there starts its bot")]
    OnlyYouStartCards,
    #[error("only you change what a card in Ready is about: it starts its bot as it is")]
    OnlyYouChangeReadyCards,
}

/// Whether `by` may make `change` (spec §9.3).
///
/// A card in Ready starts its bot with your authorization, so a bot may
/// neither put a card there nor change what one waiting there is about; it
/// may still move it out.
pub fn check_change(by: &Who, change: Change) -> Result<(), Refusal> {
    if matches!(by, Who::You) {
        return Ok(());
    }
    match change {
        Change::Create(Column::Ready)
        | Change::Move {
            to: Column::Ready, ..
        } => Err(Refusal::OnlyYouStartCards),
        Change::Edit {
            column: Column::Ready,
            defines_work: true,
        } => Err(Refusal::OnlyYouChangeReadyCards),
        Change::Create(_) | Change::Move { .. } | Change::Edit { .. } => Ok(()),
    }
}

/// The bot a card starts, if it starts now: it's in Ready, a bot is
/// responsible for it and every card it waits for is done.
pub fn starts(column: Column, assignee: Option<&Who>, blockers_done: bool) -> Option<&Slug> {
    if column != Column::Ready || !blockers_done {
        return None;
    }
    assignee.and_then(Who::bot)
}

/// What about a card decides whether it starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Readiness<'a> {
    pub column: Column,
    pub assignee: Option<&'a Who>,
    pub blocked_by: &'a [i64],
}

/// Whether a change brings a card to start (spec §10.1).
///
/// It does when the card comes into Ready, or while there it gets another
/// bot or other cards to wait for (the same cards named in another order
/// aren't other cards). `before` is `None` for a new card.
///
/// Nothing else starts a card, so starting is an edge, not a state: a card
/// that stays in Ready without starting (its bot was still at work on it,
/// say) starts only when you move it there again.
pub fn arrives(before: Option<Readiness<'_>>, after: Readiness<'_>) -> bool {
    if after.column != Column::Ready {
        return false;
    }
    before.is_none_or(|b| {
        b.column != Column::Ready
            || b.assignee != after.assignee
            || cards(b.blocked_by) != cards(after.blocked_by)
    })
}

/// The cards a list names, whatever their order.
fn cards(numbers: &[i64]) -> std::collections::BTreeSet<i64> {
    numbers.iter().copied().collect()
}

/// Whether a change lets the cards waiting for this one start: it reached
/// Done.
pub fn finishes(before: Option<Column>, after: Column) -> bool {
    after == Column::Done && before != Some(Column::Done)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bot(id: &str) -> Who {
        Who::Bot(Slug::new(id).unwrap())
    }

    #[test]
    fn due_dates_are_days() {
        assert_eq!(
            parse_due("2026-12-15").map(|d| d.to_string()),
            Some("2026-12-15".into())
        );
        for not in [
            "2026-02-30",
            "2026-12-15T10:00",
            "2026-1-5",
            "15.12.2026",
            "",
            "tomorrow",
        ] {
            assert_eq!(parse_due(not), None, "{not}");
        }
    }

    #[test]
    fn who_reads_back_as_written() {
        for who in [Who::You, Who::Forge, bot("developer")] {
            assert_eq!(Who::parse(&who.to_text()), Some(who));
        }
        for not in [
            "",
            "You",
            "developer",
            "bot:",
            "bot:Dev",
            "bot:you!",
            "bot:forge!",
        ] {
            assert_eq!(Who::parse(not), None, "{not}");
        }
    }

    #[test]
    fn only_you_put_a_card_in_ready() {
        let into_ready = [
            Change::Create(Column::Ready),
            Change::Move {
                from: Column::Backlog,
                to: Column::Ready,
            },
            Change::Move {
                from: Column::Done,
                to: Column::Ready,
            },
        ];
        for change in into_ready {
            assert_eq!(check_change(&Who::You, change), Ok(()), "{change:?}");
            for by in [bot("product-owner"), Who::Forge] {
                assert_eq!(
                    check_change(&by, change),
                    Err(Refusal::OnlyYouStartCards),
                    "{by:?} {change:?}"
                );
            }
        }
    }

    #[test]
    fn only_you_change_what_a_card_in_ready_is_about() {
        let change = Change::Edit {
            column: Column::Ready,
            defines_work: true,
        };
        assert_eq!(check_change(&Who::You, change), Ok(()));
        for by in [bot("developer"), Who::Forge] {
            assert_eq!(
                check_change(&by, change),
                Err(Refusal::OnlyYouChangeReadyCards),
                "{by:?}"
            );
        }
    }

    #[test]
    fn bots_work_the_rest_of_the_board() {
        let dev = bot("developer");
        let allowed = [
            Change::Create(Column::Backlog),
            Change::Create(Column::Done),
            Change::Move {
                from: Column::Ready,
                to: Column::Backlog,
            },
            Change::Move {
                from: Column::InProgress,
                to: Column::Done,
            },
            Change::Edit {
                column: Column::Ready,
                defines_work: false,
            },
            Change::Edit {
                column: Column::Backlog,
                defines_work: true,
            },
        ];
        for change in allowed {
            assert_eq!(check_change(&dev, change), Ok(()), "{change:?}");
        }
    }

    #[test]
    fn a_card_arrives_to_start_only_by_coming_into_ready_or_changing_there() {
        let dev = bot("developer");
        let qa = bot("qa");
        let at = |column, assignee, blocked_by| Readiness {
            column,
            assignee,
            blocked_by,
        };
        let ready = at(Column::Ready, Some(&dev), &[]);
        let arriving = [
            (None, ready),
            (Some(at(Column::Backlog, Some(&dev), &[])), ready),
            (Some(at(Column::InProgress, Some(&dev), &[])), ready),
            (Some(at(Column::Ready, None, &[])), ready),
            (Some(at(Column::Ready, Some(&qa), &[])), ready),
            (Some(at(Column::Ready, Some(&dev), &[4])), ready),
        ];
        for (before, after) in arriving {
            assert!(arrives(before, after), "{before:?} → {after:?}");
        }
        let waits = at(Column::Ready, Some(&dev), &[3, 4]);
        let staying = [
            // Still in Ready with the same bot and blockers: a title or a
            // priority changed, which starts nothing.
            (Some(ready), ready),
            // The same blockers, reordered (review 12).
            (Some(waits), at(Column::Ready, Some(&dev), &[4, 3])),
            (None, at(Column::Backlog, Some(&dev), &[])),
            (Some(ready), at(Column::InProgress, Some(&dev), &[])),
            (Some(ready), at(Column::Done, Some(&dev), &[])),
        ];
        for (before, after) in staying {
            assert!(!arrives(before, after), "{before:?} → {after:?}");
        }
        assert!(finishes(Some(Column::Review), Column::Done));
        assert!(finishes(None, Column::Done));
        assert!(!finishes(Some(Column::Done), Column::Done));
        assert!(!finishes(Some(Column::Done), Column::Review));
    }

    #[test]
    fn a_card_starts_its_bot_in_ready_once_nothing_blocks_it() {
        let dev = bot("developer");
        assert_eq!(
            starts(Column::Ready, Some(&dev), true).map(Slug::as_str),
            Some("developer")
        );
        let none = [
            (Column::Ready, Some(&dev), false),
            (Column::Ready, Some(&Who::You), true),
            (Column::Ready, Some(&Who::Forge), true),
            (Column::Ready, None, true),
            (Column::Backlog, Some(&dev), true),
            (Column::InProgress, Some(&dev), true),
        ];
        for (column, assignee, blockers_done) in none {
            assert_eq!(
                starts(column, assignee, blockers_done),
                None,
                "{column} {assignee:?} {blockers_done}"
            );
        }
    }
}
