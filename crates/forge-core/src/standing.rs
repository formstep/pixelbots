//! How a run, a bot and a card stands (spec §17.2), in one word.
//!
//! It's worked out here alone and sent with each, so the terminal, the CLI
//! and the phone say the same of it. What's theirs is the mark, the color
//! and the word they show for it.

use crate::board::{Column, Who};
use crate::run::{RunStatus, WaitReason};
use crate::workflow::WorkflowStatus;

str_enum!(
    /// How a run, a bot or a card stands. Those from `WaitsForCards` on are
    /// a card's only.
    Standing {
        /// It hasn't begun: another run has its place.
        Queued => "queued",
        /// It's at work, or waits for another bot's answer.
        Working => "working",
        /// It goes on once you answer.
        AsksYou => "asks_you",
        /// Your Claude limit has reset, and it goes on once you say so.
        CanGoOn => "can_go_on",
        /// It goes on once your Claude limit resets.
        WaitsForClaude => "waits_for_claude",
        /// Claude Code was started and says nothing.
        NotStarting => "not_starting",
        Finished => "finished",
        Failed => "failed",
        /// You stopped it.
        Stopped => "stopped",
        /// You said no to it before it began.
        NotStarted => "not_started",
        /// It's held, and goes on by itself or once you let it.
        Paused => "paused",
        /// forged died under it, and you say whether it goes on.
        Interrupted => "interrupted",
        /// It starts once other cards are done.
        WaitsForCards => "waits_for_cards",
        /// It's where a card's bot starts, and has none.
        NeedsABot => "needs_a_bot",
        /// It can't start: your checkout is on no branch.
        OnNoBranch => "on_no_branch",
        /// Its work comes into your branch.
        ComingIn => "coming_in",
        /// Its work didn't come in twice, and you say what now.
        DidntComeIn => "didnt_come_in",
    }
);

impl Standing {
    pub fn of_run(status: RunStatus, wait: Option<WaitReason>) -> Self {
        match status {
            RunStatus::Queued => Self::Queued,
            RunStatus::Running => Self::Working,
            RunStatus::Waiting => match wait {
                Some(WaitReason::Question) => Self::Working,
                Some(WaitReason::Provider) => Self::WaitsForClaude,
                Some(WaitReason::GoOn) => Self::CanGoOn,
                Some(WaitReason::Start) => Self::NotStarting,
                Some(
                    WaitReason::Permission
                    | WaitReason::Gate
                    | WaitReason::Budget
                    | WaitReason::You,
                )
                | None => Self::AsksYou,
            },
            RunStatus::Proposed => Self::AsksYou,
            RunStatus::Completed => Self::Finished,
            RunStatus::Failed => Self::Failed,
            RunStatus::Cancelled => Self::Stopped,
            RunStatus::Rejected => Self::NotStarted,
            RunStatus::Suspended => Self::Paused,
            RunStatus::Interrupted => Self::Interrupted,
        }
    }

    /// Of a workflow run: one that a step paused asks you, one that you
    /// paused doesn't.
    pub fn of_workflow_run(status: WorkflowStatus, you_paused: bool) -> Self {
        match status {
            WorkflowStatus::Running => Self::Working,
            WorkflowStatus::Paused if you_paused => Self::Paused,
            WorkflowStatus::Paused | WorkflowStatus::WaitingGate => Self::AsksYou,
            WorkflowStatus::Completed => Self::Finished,
            WorkflowStatus::Failed => Self::Failed,
            WorkflowStatus::Cancelled => Self::Stopped,
        }
    }

    /// Whether a run that stands so waits for you to do something about it.
    pub fn waits_for_you(self) -> bool {
        matches!(self, Self::AsksYou | Self::CanGoOn)
    }

    /// Whether a run that stands so won't go on, by itself or by your
    /// answer.
    fn is_over(self) -> bool {
        matches!(
            self,
            Self::Finished | Self::Failed | Self::Stopped | Self::NotStarted
        )
    }
}

/// How far a card's work is on its way into your branch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Coming {
    /// By itself.
    In,
    /// Once you answer what works in its copy.
    AsksYou,
}

/// What a card's standing is worked out from.
#[derive(Debug, Clone, Copy)]
pub struct CardNow<'a> {
    pub column: Column,
    pub assignee: Option<&'a Who>,
    /// The column it's in starts a card's own bot, and nothing else.
    pub starts_only_its_bot: bool,
    /// Its newest run.
    pub run: Option<Standing>,
    /// Its older runs that haven't ended.
    pub older: &'a [Standing],
    /// Its newest workflow run.
    pub workflow_run: Option<Standing>,
    pub coming: Option<Coming>,
    /// You're asked what to do, its work not having come in twice.
    pub didnt_come_in: bool,
    /// The cards it waits for.
    pub waits_for: &'a [i64],
    pub on_no_branch: bool,
}

impl CardNow<'_> {
    /// How the card stands, if there's more to say than its column does.
    ///
    /// What came of its work comes first, then what your Claude limit holds
    /// up, unless something asks you all the same. In Ready it's a run that
    /// still goes, else why it hasn't started, else its newest run. A done
    /// card says nothing of work that went well.
    pub fn standing(&self) -> Option<Standing> {
        if self.didnt_come_in {
            return Some(Standing::DidntComeIn);
        }
        if self.coming == Some(Coming::In) {
            return Some(Standing::ComingIn);
        }
        if let Some(held) = self.held_by_limit() {
            return Some(held);
        }
        let waits = (!self.waits_for.is_empty()).then_some(Standing::WaitsForCards);
        let work = self.work();
        match self.column {
            Column::Ready if work.is_some_and(|work| !work.is_over()) => work,
            Column::Ready => waits.or_else(|| self.cant_start()).or(work),
            Column::Backlog => waits.or(work),
            Column::InProgress | Column::Review => work,
            Column::Done => work.filter(|work| *work != Standing::Finished),
        }
    }

    /// The limit that holds up its newest run, a step's too: its workflow
    /// run stands still as long as it does. What asks you says more than
    /// what only waits for the reset.
    fn held_by_limit(&self) -> Option<Standing> {
        let asks =
            |standing: &Standing| matches!(standing, Standing::AsksYou | Standing::NotStarting);
        match self.run? {
            Standing::CanGoOn => Some(Standing::CanGoOn),
            Standing::WaitsForClaude => {
                let mut others = self.workflow_run.iter().chain(self.older).copied();
                Some(others.find(asks).unwrap_or(Standing::WaitsForClaude))
            }
            _ => None,
        }
    }

    /// Its workflow run, whose steps are its runs too, unless a run of its
    /// own goes while the workflow run doesn't.
    fn work(&self) -> Option<Standing> {
        let goes = |standing: Option<Standing>| standing.is_some_and(|it| !it.is_over());
        if goes(self.run) && !goes(self.workflow_run) {
            self.run
        } else {
            self.workflow_run.or(self.run)
        }
    }

    fn cant_start(&self) -> Option<Standing> {
        let for_a_bot = matches!(self.assignee, Some(Who::Bot(_)));
        if self.on_no_branch {
            Some(Standing::OnNoBranch)
        } else if !for_a_bot && self.starts_only_its_bot {
            Some(Standing::NeedsABot)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Standing::{
        AsksYou, CanGoOn, ComingIn, DidntComeIn, Failed, Finished, Interrupted, NeedsABot,
        NotStarted, NotStarting, OnNoBranch, Paused, Queued, Stopped, WaitsForCards,
        WaitsForClaude, Working,
    };
    use super::*;
    use crate::Slug;

    #[test]
    fn a_runs_status_and_why_it_waits_are_one_word() {
        use RunStatus as S;
        use WaitReason as W;
        for (status, wait, stands) in [
            (S::Proposed, None, AsksYou),
            (S::Queued, None, Queued),
            (S::Running, None, Working),
            (S::Waiting, None, AsksYou),
            (S::Waiting, Some(W::Permission), AsksYou),
            (S::Waiting, Some(W::Gate), AsksYou),
            (S::Waiting, Some(W::Budget), AsksYou),
            (S::Waiting, Some(W::You), AsksYou),
            (S::Waiting, Some(W::Question), Working),
            (S::Waiting, Some(W::Provider), WaitsForClaude),
            (S::Waiting, Some(W::GoOn), CanGoOn),
            (S::Waiting, Some(W::Start), NotStarting),
            (S::Completed, None, Finished),
            (S::Failed, None, Failed),
            (S::Cancelled, None, Stopped),
            (S::Rejected, None, NotStarted),
            (S::Suspended, None, Paused),
            (S::Interrupted, None, Interrupted),
        ] {
            let word = Standing::of_run(status, wait);
            assert_eq!(word, stands, "{status:?} {wait:?}");
            assert_eq!(word.is_over(), status.is_terminal(), "{status:?}");
        }
    }

    #[test]
    fn a_workflow_run_you_paused_doesnt_ask_you() {
        use WorkflowStatus as S;
        for (status, you_paused, stands) in [
            (S::Running, false, Working),
            (S::Paused, false, AsksYou),
            (S::Paused, true, Paused),
            (S::WaitingGate, false, AsksYou),
            (S::Completed, false, Finished),
            (S::Failed, false, Failed),
            (S::Cancelled, false, Stopped),
        ] {
            let word = Standing::of_workflow_run(status, you_paused);
            assert_eq!(word, stands, "{status:?}");
        }
    }

    #[test]
    fn a_run_that_stands_still_by_itself_doesnt_wait_for_you() {
        let waits = Standing::ALL.iter().filter(|it| it.waits_for_you());
        assert_eq!(waits.collect::<Vec<_>>(), [&AsksYou, &CanGoOn]);
    }

    /// A card of nobody's in `column`, which has started nothing.
    fn card(column: Column) -> CardNow<'static> {
        CardNow {
            column,
            assignee: None,
            starts_only_its_bot: column == Column::Ready,
            run: None,
            older: &[],
            workflow_run: None,
            coming: None,
            didnt_come_in: false,
            waits_for: &[],
            on_no_branch: false,
        }
    }

    const COLUMNS: [Column; 5] = [
        Column::Backlog,
        Column::Ready,
        Column::InProgress,
        Column::Review,
        Column::Done,
    ];

    #[test]
    fn a_card_in_ready_says_why_it_hasnt_started() {
        let dev = Who::Bot(Slug::new("developer").expect("a slug"));
        let nobodys = card(Column::Ready);
        assert_eq!(nobodys.standing(), Some(NeedsABot));
        let yours = CardNow {
            assignee: Some(&Who::You),
            ..nobodys
        };
        assert_eq!(yours.standing(), Some(NeedsABot));
        let a_routine_starts_one = CardNow {
            starts_only_its_bot: false,
            ..nobodys
        };
        assert_eq!(a_routine_starts_one.standing(), None);
        let its = CardNow {
            assignee: Some(&dev),
            ..nobodys
        };
        assert_eq!(its.standing(), None);
        let held = CardNow {
            on_no_branch: true,
            ..nobodys
        };
        assert_eq!(held.standing(), Some(OnNoBranch));
        let waits = CardNow {
            waits_for: &[62],
            ..held
        };
        assert_eq!(waits.standing(), Some(WaitsForCards), "first of all");
        let ran = |run| CardNow {
            run: Some(run),
            ..waits
        };
        assert_eq!(ran(Queued).standing(), Some(Queued), "it has started");
        assert_eq!(ran(Failed).standing(), Some(WaitsForCards));
        let again = CardNow {
            run: Some(Failed),
            ..its
        };
        assert_eq!(again.standing(), Some(Failed));
    }

    #[test]
    fn what_a_card_waits_for_is_said_only_before_it_starts() {
        for column in COLUMNS {
            let waits = CardNow {
                waits_for: &[62],
                ..card(column)
            };
            let before = matches!(column, Column::Backlog | Column::Ready);
            let says = before.then_some(WaitsForCards);
            assert_eq!(waits.standing(), says, "{column:?}");
        }
    }

    #[test]
    fn a_done_card_says_nothing_of_work_that_went_well() {
        let ran = |column, run| CardNow {
            run: Some(run),
            ..card(column)
        };
        assert_eq!(ran(Column::Review, Finished).standing(), Some(Finished));
        assert_eq!(ran(Column::Done, Finished).standing(), None);
        assert_eq!(ran(Column::Done, Failed).standing(), Some(Failed));
    }

    #[test]
    fn a_card_stands_as_its_workflow_run_does_unless_only_its_own_run_goes() {
        let both = |run, workflow_run| CardNow {
            run: Some(run),
            workflow_run: Some(workflow_run),
            ..card(Column::InProgress)
        };
        assert_eq!(both(Finished, AsksYou).standing(), Some(AsksYou));
        assert_eq!(both(Working, Paused).standing(), Some(Paused));
        assert_eq!(both(Failed, Finished).standing(), Some(Finished));
        assert_eq!(both(Working, Finished).standing(), Some(Working));
    }

    #[test]
    fn a_limit_holds_a_card_up_wherever_it_is_unless_something_asks_you() {
        for column in COLUMNS {
            for held in [WaitsForClaude, CanGoOn] {
                let limited = CardNow {
                    run: Some(held),
                    workflow_run: Some(Working),
                    waits_for: &[62],
                    ..card(column)
                };
                assert_eq!(limited.standing(), Some(held), "{column:?}");
            }
        }
        let limited = CardNow {
            run: Some(WaitsForClaude),
            ..card(Column::InProgress)
        };
        let gate = CardNow {
            workflow_run: Some(AsksYou),
            ..limited
        };
        assert_eq!(gate.standing(), Some(AsksYou));
        for (older, says) in [
            (AsksYou, AsksYou),
            (NotStarting, NotStarting),
            (CanGoOn, WaitsForClaude),
            (Working, WaitsForClaude),
        ] {
            let older = CardNow {
                older: &[older],
                ..limited
            };
            assert_eq!(older.standing(), Some(says));
        }
    }

    #[test]
    fn what_came_of_its_work_says_most_unless_that_waits_for_your_answer() {
        let asks = CardNow {
            run: Some(AsksYou),
            ..card(Column::InProgress)
        };
        let coming = |coming| CardNow {
            coming: Some(coming),
            ..asks
        };
        assert_eq!(coming(Coming::In).standing(), Some(ComingIn));
        assert_eq!(coming(Coming::AsksYou).standing(), Some(AsksYou));
        let missed = CardNow {
            didnt_come_in: true,
            run: Some(Finished),
            ..asks
        };
        assert_eq!(missed.standing(), Some(DidntComeIn));
    }

    #[test]
    fn its_words_are_pinned() {
        let words: Vec<_> = Standing::ALL.iter().map(|it| it.as_str()).collect();
        assert_eq!(
            words,
            [
                "queued",
                "working",
                "asks_you",
                "can_go_on",
                "waits_for_claude",
                "not_starting",
                "finished",
                "failed",
                "stopped",
                "not_started",
                "paused",
                "interrupted",
                "waits_for_cards",
                "needs_a_bot",
                "on_no_branch",
                "coming_in",
                "didnt_come_in"
            ]
        );
    }
}
