//! How forged would say that what a test makes up stands. The rule itself is
//! forge-core's (`standing`), tested there: these are the plain cases of it
//! that the drawn pages have, and a test of another sets its standing itself.

use forge_proto::{
    Actor, BotStatus, CardColumn, CardInfo, ComingNow, RunStatus, RunSummary, Standing, WaitReason,
    WorkflowStatus,
};

pub(crate) fn run(status: RunStatus, wait: Option<WaitReason>) -> Standing {
    match (status, wait) {
        (RunStatus::Queued, _) => Standing::Queued,
        (RunStatus::Running, _) | (RunStatus::Waiting, Some(WaitReason::Question)) => {
            Standing::Working
        }
        (RunStatus::Waiting, Some(WaitReason::Provider)) => Standing::WaitsForClaude,
        (RunStatus::Waiting, Some(WaitReason::GoOn)) => Standing::CanGoOn,
        (RunStatus::Waiting, Some(WaitReason::Start)) => Standing::NotStarting,
        (RunStatus::Waiting | RunStatus::Proposed, _) => Standing::AsksYou,
        (RunStatus::Completed, _) => Standing::Finished,
        (RunStatus::Failed, _) => Standing::Failed,
        (RunStatus::Cancelled, _) => Standing::Stopped,
        (RunStatus::Rejected, _) => Standing::NotStarted,
        (RunStatus::Suspended, _) => Standing::Paused,
        (RunStatus::Interrupted, _) => Standing::Interrupted,
    }
}

/// `run` got to `status`, and waits for `wait`.
pub(crate) fn now(run: &mut RunSummary, status: RunStatus, wait: Option<WaitReason>) {
    (run.status, run.wait_reason) = (status, wait);
    run.standing = self::run(status, wait);
}

pub(crate) fn bot(status: BotStatus) -> Option<Standing> {
    match status {
        BotStatus::Idle => None,
        BotStatus::Queued => Some(Standing::Queued),
        BotStatus::Running => Some(Standing::Working),
        BotStatus::Waiting => Some(Standing::AsksYou),
        BotStatus::Interrupted => Some(Standing::Interrupted),
    }
}

pub(crate) fn workflow(status: WorkflowStatus, you_paused: bool) -> Standing {
    match status {
        WorkflowStatus::Running => Standing::Working,
        WorkflowStatus::Paused if you_paused => Standing::Paused,
        WorkflowStatus::Paused | WorkflowStatus::WaitingGate => Standing::AsksYou,
        WorkflowStatus::Completed => Standing::Finished,
        WorkflowStatus::Failed => Standing::Failed,
        WorkflowStatus::Cancelled => Standing::Stopped,
    }
}

/// `card` as forged sends it, by what else it holds, in forge-core's order.
///
/// What the card doesn't hold, a test sets itself: an older run that asks
/// you, work that didn't come in twice, and a card without a bot in a Ready
/// column that starts something else too, which needs none.
pub(crate) fn card(mut card: CardInfo) -> CardInfo {
    if let Some(run) = &mut card.run {
        run.standing = self::run(run.status, run.wait_reason);
    }
    if let Some(flow) = &mut card.workflow_run {
        flow.standing = workflow(flow.status, flow.you_paused);
    }
    let its_run = card.run.as_ref().map(|run| run.standing);
    let its_flow = card.workflow_run.as_ref().map(|flow| flow.standing);
    let limit = match its_run {
        Some(Standing::WaitsForClaude) if its_flow == Some(Standing::AsksYou) => its_flow,
        Some(Standing::WaitsForClaude | Standing::CanGoOn) => its_run,
        _ => None,
    };
    let coming = card.coming.as_ref().map(|coming| &coming.now);
    let comes_by_itself =
        coming.is_some_and(|now| !matches!(now, ComingNow::Once { asks: true, .. }));
    let own = its_run.filter(|_| goes(its_run) && !goes(its_flow));
    let work = own.or(its_flow).or(its_run);
    let waits = !card.waits_for.is_empty();
    let has_a_bot = matches!(card.assignee, Some(Actor::Bot(_)));
    card.standing = match card.column {
        _ if comes_by_itself => Some(Standing::ComingIn),
        _ if limit.is_some() => limit,
        CardColumn::Ready if goes(work) => work,
        CardColumn::Ready | CardColumn::Backlog if waits => Some(Standing::WaitsForCards),
        CardColumn::Ready if card.on_no_branch.is_some() => Some(Standing::OnNoBranch),
        CardColumn::Ready if !has_a_bot => Some(Standing::NeedsABot),
        CardColumn::Done => work.filter(|work| *work != Standing::Finished),
        _ => work,
    };
    card
}

/// Whether there's a run that stands so and isn't over.
fn goes(standing: Option<Standing>) -> bool {
    use Standing::{Failed, Finished, NotStarted, Stopped};
    standing.is_some_and(|it| ![Finished, Failed, Stopped, NotStarted].contains(&it))
}

/// The same for each of `cards`.
pub(crate) fn cards(cards: Vec<CardInfo>) -> Vec<CardInfo> {
    cards.into_iter().map(card).collect()
}
