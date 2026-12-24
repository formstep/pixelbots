//! The board (spec §10.1): cards in columns, each with the one
//! responsible for it, comments and an activity trail.
//!
//! A board may name its own columns ([`columns`]). Each acts as one of the
//! five in [`Column`], which is all that the rules here read.
//!
//! A card in Ready starts its bot. Only you put a card there or let one
//! there start (§9.3), so a bot can never start work for another bot:
//! [`check_change`] is that rule, [`arrives`] and [`finishes`] say which
//! changes may start a card, and [`starts`] says whether a card in Ready
//! starts. The one way a bot does is for your own request
//! ([`request::YourRequest`]). Only you write what is trusted as yours
//! ([`check_comment`]).
//!
//! What a card says fits the same limits whoever writes it, you or a bot:
//! [`title`], [`check_text`], [`labels`] and [`comment`].

pub mod columns;
pub mod request;

use crate::Slug;
use crate::chat::Trust;
use crate::text::{Lines, unseen};
use serde::{Deserialize, Serialize};

str_enum!(
    /// What a column of a board acts as, left to right: the five a board
    /// has unless it names its own ([`columns`]).
    Column {
        Backlog => "backlog",
        Ready => "ready",
        InProgress => "in_progress",
        Review => "review",
        Done => "done",
    }
);

impl Column {
    /// As Forge names it in a sentence: `In progress`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Backlog => "Backlog",
            Self::Ready => "Ready",
            Self::InProgress => "In progress",
            Self::Review => "Review",
            Self::Done => "Done",
        }
    }
}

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
    /// (spec §8.1): `[permissions.board]` in `bot.toml`. What starts work
    /// is `ready_card`'s to decide, whichever tool would do it.
    BoardAction {
        /// Make a card, in Backlog of its run's board.
        CreateCard => "create_card",
        /// Write a comment on a card of its run's board.
        Comment => "comment",
        /// Start work on its run's board, as only you otherwise can (ADR
        /// 15): make a card in Ready, move one there, or move one to Done
        /// that cards in Ready wait for. Only in a run that is your own
        /// request ([`request::YourRequest`]), and never with no rule for it.
        ReadyCard => "ready_card",
        /// Move a card of its run's board to another column, where that
        /// starts nothing.
        MoveCard => "move_card",
        /// Change a card of its run's board: its title, description,
        /// labels, priority or assignee.
        EditCard => "edit_card",
        /// Propose a new brief for `knowledge/briefs/`, which you accept
        /// or reject (ADR 19): never with no rule for it.
        ProposeBrief => "propose_brief",
        /// Propose a glossary term, a row of `knowledge/GLOSSARY.md`,
        /// which you accept or reject (spec §5.4, ADR 24): never with no
        /// rule for it.
        ProposeGlossaryTerm => "propose_glossary_term",
        /// Propose a decision record for `knowledge/adr/`, which you
        /// accept or reject (ADR 24): never with no rule for it.
        ProposeAdr => "propose_adr",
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
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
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

impl From<Who> for String {
    fn from(who: Who) -> Self {
        who.to_text()
    }
}

impl TryFrom<String> for Who {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        Self::parse(&text).ok_or_else(|| format!("not who does something on the board: {text:?}"))
    }
}

/// The longest title, in characters.
pub const MAX_TITLE: usize = 200;
/// The longest description or comment, in characters.
pub const MAX_TEXT: usize = 100_000;
/// The most labels a card has.
pub const MAX_LABELS: usize = 20;
/// The longest label, in characters.
pub const MAX_LABEL: usize = 40;

/// Why what a card would say doesn't fit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Unfit {
    #[error("a card needs a title")]
    NoTitle,
    #[error("a title is one line of at most {MAX_TITLE} characters")]
    Title,
    /// What is too long: `the description`, `the comment`.
    #[error("{0} is too long")]
    TooLong(&'static str),
    #[error("a label is a word or two of at most {MAX_LABEL} characters")]
    Label,
    #[error("a card has at most {MAX_LABELS} labels")]
    Labels,
    #[error("the comment is empty")]
    EmptyComment,
    /// What holds it (`the title`), and the character.
    #[error("{0} holds a character you wouldn't see (U+{code:04X})", code = u32::from(*.1))]
    Unseen(&'static str, char),
}

/// A title as kept: trimmed, one line, not empty, at most [`MAX_TITLE`]
/// characters.
pub fn title(text: &str) -> Result<String, Unfit> {
    let title = text.trim();
    if title.is_empty() {
        return Err(Unfit::NoTitle);
    }
    if title.chars().count() > MAX_TITLE || title.contains('\n') {
        return Err(Unfit::Title);
    }
    if let Some(c) = unseen(title, Lines::One) {
        return Err(Unfit::Unseen("the title", c));
    }
    Ok(title.to_string())
}

/// Whether a text (`what` it is: `the description`) fits in
/// [`MAX_TEXT`] characters, every one you'd see but tabs and line ends.
pub fn check_text(what: &'static str, text: &str) -> Result<(), Unfit> {
    if text.chars().count() > MAX_TEXT {
        return Err(Unfit::TooLong(what));
    }
    if let Some(c) = unseen(text, Lines::Many) {
        return Err(Unfit::Unseen(what, c));
    }
    Ok(())
}

/// Labels as kept: each trimmed, a few words you'd see every character of,
/// each once, at most [`MAX_LABELS`].
pub fn labels(labels: Vec<String>) -> Result<Vec<String>, Unfit> {
    let mut kept: Vec<String> = Vec::with_capacity(labels.len());
    for label in labels {
        let label = label.trim().to_string();
        let fits = !label.is_empty()
            && label.chars().count() <= MAX_LABEL
            && unseen(&label, Lines::One).is_none();
        if !fits {
            return Err(Unfit::Label);
        }
        if !kept.contains(&label) {
            kept.push(label);
        }
    }
    if kept.len() > MAX_LABELS {
        return Err(Unfit::Labels);
    }
    Ok(kept)
}

/// A comment as kept: trimmed, not empty, at most [`MAX_TEXT`] characters.
pub fn comment(text: &str) -> Result<String, Unfit> {
    let body = text.trim();
    if body.is_empty() {
        return Err(Unfit::EmptyComment);
    }
    check_text("the comment", body)?;
    Ok(body.to_string())
}

/// What a change to a card touches, as far as the Ready rule cares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// A new card, made in this column.
    Create(Column),
    /// The card moves from one column to another. `releases`: cards in
    /// Ready wait only for this one to be done, so the move starts them.
    Move {
        from: Column,
        to: Column,
        releases: bool,
    },
    /// The card's fields change while it's in `column`. `defines_work`:
    /// its title, description, assignee, blockers or workflow change, which
    /// is what a card in Ready starts.
    Edit { column: Column, defines_work: bool },
}

/// Why a change to a card is refused.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Refusal {
    #[error("only you put a card in Ready: a card there starts its bot")]
    OnlyYouStartCards,
    #[error("only you move a card to Done while cards in Ready wait for it: that starts them")]
    OnlyYouReleaseCards,
    #[error("only you change what a card in Ready is about: it starts its bot as it is")]
    OnlyYouChangeReadyCards,
}

/// Whether `by` may make `change` (spec §9.3).
///
/// A card in Ready starts its bot with your authorization, so a bot may
/// neither put a card there, nor let one waiting there start, nor change
/// what one there is about; it may still move it out.
pub fn check_change(by: &Who, change: Change) -> Result<(), Refusal> {
    if matches!(by, Who::You) {
        return Ok(());
    }
    match change {
        Change::Create(Column::Ready)
        | Change::Move {
            to: Column::Ready, ..
        } => Err(Refusal::OnlyYouStartCards),
        Change::Move { releases: true, .. } => Err(Refusal::OnlyYouReleaseCards),
        Change::Edit {
            column: Column::Ready,
            defines_work: true,
        } => Err(Refusal::OnlyYouChangeReadyCards),
        Change::Create(_) | Change::Move { .. } | Change::Edit { .. } => Ok(()),
    }
}

/// How far a comment is trusted, by who wrote it (spec §16.1).
///
/// Only yours is trusted as yours, a bot's as a bot's, Forge's as the
/// factory's. It follows from the author, so no caller can pass a bot's
/// comment off as anyone else's.
pub fn comment_trust(author: &Who) -> Trust {
    match author {
        Who::You => Trust::You,
        Who::Bot(_) => Trust::Bot,
        Who::Forge => Trust::Factory,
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
    fn what_a_card_says_fits_its_limits() {
        assert_eq!(title("  Export CSV \t").as_deref(), Ok("Export CSV"));
        assert_eq!(title(" "), Err(Unfit::NoTitle));
        assert_eq!(title("two\nlines"), Err(Unfit::Title));
        assert_eq!(
            title(&"é".repeat(MAX_TITLE)).map(|t| t.len()),
            Ok(MAX_TITLE * 2)
        );
        assert_eq!(title(&"t".repeat(MAX_TITLE + 1)), Err(Unfit::Title));
        // What you approve is what the bot wrote: nothing hidden or
        // reordered, in a title, a description or a comment.
        for c in ['\u{202E}', '\u{200B}', '\u{E0041}', '\r', '\u{2028}', '\t'] {
            let text = format!("Export{c} CSV");
            assert_eq!(title(&text), Err(Unfit::Unseen("the title", c)), "{c:?}");
        }
        for c in ['\u{202E}', '\u{E0041}', '\u{1b}', '\r'] {
            let text = format!("line one\nline{c} two\twith a tab");
            assert_eq!(
                check_text("the description", &text),
                Err(Unfit::Unseen("the description", c))
            );
            assert_eq!(comment(&text), Err(Unfit::Unseen("the comment", c)));
        }
        // Windows line ends are line ends.
        let crlf = "line one\r\nline two\r\n";
        assert_eq!(check_text("the description", crlf), Ok(()));
        assert_eq!(comment(crlf), Ok("line one\r\nline two".into()));
        assert_eq!(
            Unfit::Unseen("the title", '\u{202E}').to_string(),
            "the title holds a character you wouldn't see (U+202E)"
        );
        assert_eq!(check_text("the description", &"x".repeat(MAX_TEXT)), Ok(()));
        assert_eq!(
            check_text("the description", &"x".repeat(MAX_TEXT + 1)),
            Err(Unfit::TooLong("the description"))
        );
        assert_eq!(
            labels(vec![" api ".into(), "api".into(), "ui".into()]),
            Ok(vec!["api".into(), "ui".into()])
        );
        for bad in [
            "",
            "  ",
            "a\u{7}b",
            "a\u{200B}b",
            "a\tb",
            &"l".repeat(MAX_LABEL + 1),
        ] {
            assert_eq!(labels(vec![bad.into()]), Err(Unfit::Label), "{bad:?}");
        }
        let many = (0..=MAX_LABELS).map(|n| n.to_string()).collect();
        assert_eq!(labels(many), Err(Unfit::Labels));
        assert_eq!(comment("  Fixed.\n").as_deref(), Ok("Fixed."));
        assert_eq!(comment(" \n "), Err(Unfit::EmptyComment));
        assert_eq!(
            comment(&"c".repeat(MAX_TEXT + 1)),
            Err(Unfit::TooLong("the comment"))
        );
    }

    #[test]
    fn only_you_write_what_is_trusted_as_yours() {
        assert_eq!(comment_trust(&Who::You), Trust::You);
        for by in [bot("qa"), Who::Forge] {
            assert_ne!(comment_trust(&by), Trust::You, "{by:?}");
        }
        assert_eq!(
            comment_trust(&bot("qa")),
            Trust::Bot,
            "nor as the factory's"
        );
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
                releases: false,
            },
            Change::Move {
                from: Column::Done,
                to: Column::Ready,
                releases: false,
            },
        ];
        for change in into_ready {
            assert_eq!(check_change(&Who::You, change), Ok(()), "{change:?}");
            for by in [bot("lead"), Who::Forge] {
                assert_eq!(
                    check_change(&by, change),
                    Err(Refusal::OnlyYouStartCards),
                    "{by:?} {change:?}"
                );
            }
        }
    }

    #[test]
    fn only_you_move_a_card_to_done_that_others_wait_for() {
        let change = Change::Move {
            from: Column::Review,
            to: Column::Done,
            releases: true,
        };
        assert_eq!(check_change(&Who::You, change), Ok(()));
        for by in [bot("lead"), Who::Forge] {
            assert_eq!(
                check_change(&by, change),
                Err(Refusal::OnlyYouReleaseCards),
                "{by:?}"
            );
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
                releases: false,
            },
            Change::Move {
                from: Column::InProgress,
                to: Column::Done,
                releases: false,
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

    /// Sent to Follow up, both `review`, and Customer to Declined, both
    /// `done` (ADR 39): a board's names change nothing here.
    #[test]
    fn a_move_between_two_columns_that_act_the_same_starts_and_releases_nothing() {
        let dev = bot("developer");
        for acts_as in [
            Column::Backlog,
            Column::InProgress,
            Column::Review,
            Column::Done,
        ] {
            let at = Readiness {
                column: acts_as,
                assignee: Some(&dev),
                blocked_by: &[],
            };
            assert!(!arrives(Some(at), at), "{acts_as}");
            assert!(!finishes(Some(acts_as), acts_as), "{acts_as}");
            let change = Change::Move {
                from: acts_as,
                to: acts_as,
                releases: false,
            };
            assert_eq!(check_change(&dev, change), Ok(()), "{acts_as}");
        }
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
