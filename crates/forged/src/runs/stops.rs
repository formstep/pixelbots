//! What your message that's only a stop does (spec §6.2): it ends the runs
//! it's about and starts none, and Forge says in one line what came of it. On
//! a card that's all that works on it, its workflow run too; a stop in a chat
//! leaves cards alone, and names those at work.
//! Which message is one is `forge_core::chat::stop`'s to say.
//!
//! The runs are read in the transaction that keeps your message, so a run
//! that a message before it queued is among them, and one that a later
//! message starts isn't. A run queued and not driven yet is cancelled in the
//! store, where its task looks once more before it begins.

use crate::daemon::Daemon;
use crate::host::{FactoryHost, post_notice};
use crate::workflows::{Control, control};
use forge_core::chat::{Place, Stop};
use forge_core::run::RunStatus;
use forge_core::text::listed;
use forge_core::workflow::WorkflowStatus;
use forge_store::runs::{self, Run};
use forge_store::workflow_runs::{self, WorkflowRun};
use forge_store::{Connection, StoreError, cards};
use std::sync::Arc;
use std::time::Duration;

/// How long the line waits for the runs told to stop to end: longer than
/// their commands get to end by themselves (spec §14.1).
const WITHIN: Duration = Duration::from_secs(10);
/// The most runs elsewhere that are told, each in a sentence.
const MAX_ELSEWHERE: usize = 5;

/// What was going on when you wrote a stop.
#[derive(Debug)]
pub struct Going {
    channel: String,
    /// The runs it ends, oldest first.
    runs: Vec<Run>,
    /// The workflow runs in its place, each with its runs under way: they
    /// go on, but on a card they end.
    workflows: Vec<(WorkflowRun, Vec<Run>)>,
    /// The cards at work that you may have meant, but which only a stop on
    /// the card ends, each with who works on it.
    cards: Vec<(String, i64)>,
    /// The same bots' runs in other places, which go on.
    elsewhere: Vec<Run>,
}

impl Going {
    /// What `whom`, told to stop in `channel`, is at.
    pub fn of(conn: &Connection, channel: &str, whom: &Stop) -> Result<Self, StoreError> {
        let told = |bot: &String| match whom {
            Stop::Everyone => true,
            Stop::Bots(bots) => bots.contains(bot),
        };
        let active = [RunStatus::Queued, RunStatus::Running, RunStatus::Waiting];
        let active = runs::with_status(conn, &active)?.into_iter();
        let on = Place::card_of(channel);
        // A card's work from before it talked there is the card's too.
        let of_card = |card: Option<i64>| on.is_some() && card == on;
        let (here, elsewhere): (Vec<Run>, Vec<Run>) = active
            .filter(|run| told(&run.bot))
            .partition(|run| run.channel == channel || of_card(run.card));
        let (at_cards, elsewhere) = elsewhere
            .into_iter()
            .partition(|run| on.is_none() && run.card.is_some());
        let mut going = Self {
            channel: channel.to_string(),
            runs: Vec::new(),
            workflows: Vec::new(),
            cards: Vec::new(),
            elsewhere,
        };
        for run in at_cards {
            going.at_card(run.bot, run.card);
        }
        for run in here {
            let id = run.workflow_run.as_deref();
            let of = id.map(|id| workflow_runs::get(conn, id)).transpose()?;
            match of.flatten() {
                Some(workflow) => going.runs_of(workflow).push(run),
                None => going.runs.push(run),
            }
        }
        // One may be at a check, which no bot runs, or on a card wait for you.
        let card = on.map(|card| cards::get(conn, card)).transpose()?.flatten();
        let its_bot = card.as_ref().and_then(|card| card.assignee.as_ref()?.bot());
        if *whom == Stop::Everyone || its_bot.is_some_and(|bot| told(&bot.to_string())) {
            let mut all = workflow_runs::with_status(conn, WorkflowStatus::Running)?;
            if on.is_some() {
                all.extend(workflow_runs::with_status(conn, WorkflowStatus::Paused)?);
            }
            for workflow in all {
                if workflow.channel == channel || of_card(workflow.card) {
                    going.runs_of(workflow);
                } else if on.is_none() && !going.cards.iter().any(|c| Some(c.1) == workflow.card) {
                    let who = format!("The workflow `{}`", workflow.workflow);
                    going.at_card(who, workflow.card);
                }
            }
        }
        Ok(going)
    }

    /// `who` is at work on `card`, if that's one, said once.
    fn at_card(&mut self, who: String, card: Option<i64>) {
        let at = card.map(|card| (who, card));
        self.cards.extend(at.filter(|at| !self.cards.contains(at)));
    }

    /// The runs under way of `workflow`, listed from now on.
    fn runs_of(&mut self, workflow: WorkflowRun) -> &mut Vec<Run> {
        let known = self.workflows.iter().position(|(w, _)| w.id == workflow.id);
        let at = known.unwrap_or_else(|| {
            self.workflows.push((workflow, Vec::new()));
            self.workflows.len() - 1
        });
        &mut self.workflows[at].1
    }

    /// End the runs it's about as you cancel one ([`super::cancel`]), and
    /// say there what came of it once they have ended.
    pub async fn stop(mut self, daemon: &Daemon, host: &FactoryHost) -> Result<(), StoreError> {
        if self.is_on_a_card() {
            self.end_workflows(daemon, host).await?;
        }
        let ids: Arc<[String]> = self.runs.iter().map(|run| run.id.clone()).collect();
        end(daemon, host, &ids).await?;
        let notice = daemon.ids.new_uuid().to_string();
        host.write(daemon.now_ms(), move |tx| {
            let text = self.came_of_it(&read(tx.conn(), &ids)?);
            post_notice(tx, &notice, &self.channel, &text, None)
        })
        .await
    }

    fn is_on_a_card(&self) -> bool {
        Place::card_of(&self.channel).is_some()
    }

    /// Cancel the workflow runs here, first, so that none starts its next
    /// step; their runs then end as the others do. One that ended meanwhile
    /// isn't said to have been stopped.
    async fn end_workflows(
        &mut self,
        daemon: &Daemon,
        host: &FactoryHost,
    ) -> Result<(), StoreError> {
        for (workflow, runs) in std::mem::take(&mut self.workflows) {
            self.runs.extend(runs);
            match control(daemon, host, workflow.number, Control::Cancel).await {
                Ok(_) => self.workflows.push((workflow, Vec::new())),
                Err(StoreError::Conflict(_)) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    /// The line about it: `now` are the runs it's about as they are now.
    fn came_of_it(&self, now: &[Run]) -> String {
        let (mut stopped, mut ended, mut still) = (Vec::new(), Vec::new(), Vec::new());
        for run in now {
            match run.status {
                RunStatus::Cancelled => stopped.push(run),
                status if status.is_terminal() => ended.push(run),
                _ => still.push(run),
            }
        }
        let nothing = stopped.is_empty() && still.is_empty() && self.workflows.is_empty();
        let mut said = Vec::new();
        if !stopped.is_empty() {
            let s = if stopped.len() == 1 { "" } else { "s" };
            let bots = by_bot(&stopped);
            said.push(format!("Stopped {} run{s}: {bots}.", stopped.len()));
        }
        if nothing {
            said.push("Nothing is running here.".into());
        }
        if !ended.is_empty() {
            said.push(format!("{} had already ended.", theirs(ended)));
        }
        if !still.is_empty() {
            let are = if still.len() == 1 { "is" } else { "are" };
            said.push(format!("{} {are} still stopping.", theirs(still)));
        }
        said.extend(self.workflows.iter().map(|(w, runs)| {
            if self.is_on_a_card() {
                format!("Stopped the workflow `{}`.", w.workflow)
            } else {
                goes_on(w, runs)
            }
        }));
        said.extend(at_work(&self.cards));
        if nothing {
            said.extend(self.elsewhere.iter().take(MAX_ELSEWHERE).map(is_elsewhere));
            match self.elsewhere.len().saturating_sub(MAX_ELSEWHERE) {
                0 => {}
                1 => said.push("1 more is running elsewhere.".into()),
                more => said.push(format!("{more} more are running elsewhere.")),
            }
        }
        said.join(" ")
    }
}

/// Stop the runs `ids` and wait for them to end, for [`WITHIN`] at most.
///
/// Whatever happens is a reason to look again: a run told to stop may have
/// begun to wait at that moment, with nothing driving it that would hear.
async fn end(daemon: &Daemon, host: &FactoryHost, ids: &Arc<[String]>) -> Result<(), StoreError> {
    let until = tokio::time::Instant::now() + WITHIN;
    let mut seq = host.seq.subscribe();
    loop {
        let of = Arc::clone(ids);
        let mut going = host.store.read(move |c| read(c, &of)).await?;
        going.retain(|run| !run.status.is_terminal());
        if going.is_empty() {
            return Ok(());
        }
        // Each is told before what the first leaves behind is cleared away.
        let mut cancelled = Vec::new();
        for run in &going {
            match super::stop(daemon, host, run).await {
                Ok(Some(run)) => cancelled.push(run.id),
                // It ends itself, or ended meanwhile.
                Ok(None) | Err(StoreError::Conflict(_)) => {}
                Err(e) => {
                    tracing::error!(run = run.number, error = %e, "a run you stopped goes on");
                }
            }
        }
        for id in cancelled {
            // What fails in it is logged there.
            let _ = super::run_ended(daemon, host, &id).await;
        }
        let changed = tokio::time::timeout_at(until, seq.changed()).await;
        if !matches!(changed, Ok(Ok(()))) {
            return Ok(());
        }
    }
}

/// The runs `ids` as they are now.
fn read(conn: &Connection, ids: &[String]) -> Result<Vec<Run>, StoreError> {
    let found = ids.iter().filter_map(|id| runs::get(conn, id).transpose());
    found.collect()
}

/// `qa #158, developer #153 and #156`: each bot once, the one with the
/// newest run first.
fn by_bot(runs: &[&Run]) -> String {
    let mut bots: Vec<(&str, Vec<String>)> = Vec::new();
    for run in runs.iter().rev() {
        let number = format!("#{}", run.number);
        match bots.iter_mut().find(|(bot, _)| *bot == run.bot) {
            Some((_, numbers)) => numbers.insert(0, number),
            None => bots.push((&run.bot, vec![number])),
        }
    }
    let each = bots.iter().map(|(bot, n)| format!("{bot} {}", listed(n)));
    each.collect::<Vec<_>>().join(", ")
}

/// `qa's #158 and developer's #159`.
fn theirs<'r>(runs: impl IntoIterator<Item = &'r Run>) -> String {
    let each = runs.into_iter().map(its);
    listed(&each.collect::<Vec<_>>())
}

fn its(run: &Run) -> String {
    format!("{}'s #{}", run.bot, run.number)
}

/// That a workflow run goes on, and how to stop it.
fn goes_on(workflow: &WorkflowRun, runs: &[Run]) -> String {
    let with = if runs.is_empty() {
        String::new()
    } else {
        format!(", with {}", theirs(runs))
    };
    format!(
        "The workflow `{}` goes on{with}: `forge workflow cancel {}` stops it.",
        workflow.workflow, workflow.number
    )
}

/// `developer is still at work on #83 and #84.`: each once.
fn at_work(cards: &[(String, i64)]) -> Vec<String> {
    let mut each: Vec<(&str, Vec<String>)> = Vec::new();
    for (who, card) in cards {
        let card = format!("#{card}");
        match each.iter_mut().find(|(known, _)| known == who) {
            Some((_, on)) => on.push(card),
            None => each.push((who, vec![card])),
        }
    }
    let each = each.into_iter();
    each.map(|(who, on)| format!("{who} is still at work on {}.", listed(&on)))
        .collect()
}

fn is_elsewhere(run: &Run) -> String {
    let place = match Place::read(&run.channel) {
        Some(Place::Bot(bot)) if bot == run.bot => "in its own chat".into(),
        Some(Place::Bot(bot)) => format!("in {bot}'s chat"),
        Some(Place::Card(card)) => format!("on card #{card}"),
        Some(Place::Project(project)) => format!("in {project}'s chat"),
        Some(Place::Lead) => "in the factory's chat".into(),
        None => format!("in #{}", run.channel),
    };
    format!("{} is {} {place}.", its(run), run.status)
}

#[cfg(test)]
mod tests {
    use super::super::{RunControl, drive};
    use super::*;
    use crate::testing::{forged_with_factory, new_run};
    use forge_core::authz::Authorization;
    use forge_store::runs::{NewRun, StartedBy};
    use forge_store::workflow_runs::NewWorkflowRun;
    use forge_store::{messages, questions, steps};

    /// Queue a run of each `(id, bot, channel)`, as messages of yours whose
    /// runs aren't driven yet.
    async fn queued(host: &FactoryHost, new: &'static [(&str, &str, &str)]) -> Vec<Run> {
        let made = host.write(1, move |tx| {
            forge_store::snapshots::put(tx, "snap", "{}")?;
            let made = new.iter().map(|(id, bot, channel)| {
                forge_store::channels::ensure(tx, channel, "factory")?;
                runs::insert(tx, new_run(id, bot, channel))
            });
            made.collect::<Result<Vec<_>, _>>()
        });
        made.await.expect("the runs are made")
    }

    async fn going(host: &FactoryHost, channel: &'static str, whom: Stop) -> Going {
        let read = host.store.read(move |c| Going::of(c, channel, &whom));
        read.await.expect("read")
    }

    async fn status(host: &FactoryHost, id: &'static str) -> RunStatus {
        let run = host.store.read(move |c| runs::get(c, id)).await;
        run.expect("read").expect("the run").status
    }

    async fn said(host: &FactoryHost, channel: &'static str) -> Vec<String> {
        let read = host.store.read(|c| messages::history(c, channel, None, 20));
        let said = read.await.expect("read").into_iter();
        said.map(|m| m.text).collect()
    }

    /// A message before the stop made its run, which nothing drives yet:
    /// the stop cancels it, and its task then finds it ended.
    #[tokio::test]
    async fn a_run_queued_before_the_stop_and_driven_after_it_never_starts() {
        let (_home, daemon, host) = forged_with_factory().await;
        let made = queued(&host, &[("a", "developer", "all")]).await;
        let run = made.into_iter().next().expect("a run");
        let stopping = going(&host, "all", Stop::Everyone).await;
        stopping.stop(&daemon, &host).await.expect("stopped");

        // Its own task, begun only now.
        let control = Arc::new(RunControl::default());
        let driven = drive(Arc::clone(&daemon), Arc::clone(&host), run, control).await;
        driven.expect("it sees the run has ended, and tries nothing");
        assert_eq!(status(&host, "a").await, RunStatus::Cancelled);
        let steps = host.store.read(|c| steps::list(c, "a")).await;
        assert_eq!(steps.expect("read"), [], "it did nothing");
        assert_eq!(said(&host, "all").await, ["Stopped 1 run: developer #1."]);
    }

    /// It's read with your message, so what a later one starts isn't in it.
    #[tokio::test]
    async fn a_run_queued_after_the_stop_goes_on() {
        let (_home, daemon, host) = forged_with_factory().await;
        queued(&host, &[("before", "developer", "all")]).await;
        let stopping = going(&host, "all", Stop::Everyone).await;
        queued(&host, &[("after", "lead", "all")]).await;
        stopping.stop(&daemon, &host).await.expect("stopped");
        assert_eq!(status(&host, "before").await, RunStatus::Cancelled);
        assert_eq!(status(&host, "after").await, RunStatus::Queued);
    }

    /// Nothing drives the asker, as after a restart, so nothing but the stop
    /// clears up what it leaves: the run its question started ends too.
    #[tokio::test]
    async fn the_question_of_a_run_nothing_drives_stops_with_it() {
        let (_home, daemon, host) = forged_with_factory().await;
        queued(&host, &[("asker", "developer", "all")]).await;
        let made = host.write(2, |tx| {
            forge_store::channels::ensure(tx, "@lead", "factory")?;
            let asker = runs::get(tx.conn(), "asker")?.expect("the asker");
            let new = NewRun {
                started_by: StartedBy::Question(&asker),
                ..new_run("answer", "lead", "@lead")
            };
            runs::insert(tx, new)?;
            questions::link(tx, "answer", "asker/1/0")
        });
        made.await.expect("its question");
        let stopping = going(&host, "all", Stop::Everyone).await;
        stopping.stop(&daemon, &host).await.expect("stopped");
        assert_eq!(status(&host, "answer").await, RunStatus::Cancelled);
    }

    /// It ends between your message and its stop: it isn't said to have been
    /// stopped, and the others are.
    #[tokio::test]
    async fn a_run_that_ends_at_the_same_moment_had_already_ended() {
        let (_home, daemon, host) = forged_with_factory().await;
        queued(&host, &[("a", "developer", "all"), ("b", "lead", "all")]).await;
        let stopping = going(&host, "all", Stop::Everyone).await;
        let alone = going(&host, "all", Stop::Bots(vec!["lead".into()])).await;
        let ended = host.write(2, |tx| {
            runs::set_status(tx, "b", RunStatus::Running, None, None)?;
            runs::set_status(tx, "b", RunStatus::Completed, None, None)
        });
        ended.await.expect("it ended");
        stopping.stop(&daemon, &host).await.expect("stopped");
        alone.stop(&daemon, &host).await.expect("nothing to stop");
        assert_eq!(status(&host, "b").await, RunStatus::Completed);
        assert_eq!(
            said(&host, "all").await,
            [
                "Stopped 1 run: developer #1. lead's #2 had already ended.",
                "Nothing is running here. lead's #2 had already ended.",
            ]
        );
    }

    #[tokio::test]
    async fn the_line_names_each_bot_once_and_its_runs_in_order() {
        let (_home, _daemon, host) = forged_with_factory().await;
        let new = &[
            ("a", "ios-developer", "all"),
            ("b", "ios-developer", "all"),
            ("c", "qa", "all"),
            ("d", "developer", "all"),
        ];
        let mut now = queued(&host, new).await;
        let of = going(&host, "all", Stop::Everyone).await;
        for run in &mut now[..3] {
            run.status = RunStatus::Cancelled;
        }
        now[3].status = RunStatus::Completed;
        assert_eq!(
            of.came_of_it(&now),
            "Stopped 3 runs: qa #3, ios-developer #1 and #2. developer's #4 had already ended."
        );
        now[2].status = RunStatus::Running;
        assert_eq!(
            of.came_of_it(&now[2..3]),
            "qa's #3 is still stopping.",
            "it isn't counted as stopped"
        );
        now[1].status = RunStatus::Running;
        assert_eq!(
            of.came_of_it(&now[1..3]),
            "ios-developer's #2 and qa's #3 are still stopping."
        );
    }

    #[tokio::test]
    async fn with_none_to_stop_the_line_says_where_the_bots_are_at_work() {
        let (_home, daemon, host) = forged_with_factory().await;
        let new = &[
            ("a", "developer", "@developer"),
            ("b", "developer", "incidents"),
            ("c", "lead", "@developer"),
            ("d", "developer", "#80"),
        ];
        queued(&host, new).await;
        let lead = going(&host, "all", Stop::Bots(vec!["lead".into()])).await;
        lead.stop(&daemon, &host).await.expect("nothing to stop");
        let all = going(&host, "all", Stop::Everyone).await;
        all.stop(&daemon, &host).await.expect("nothing to stop");
        assert_eq!(
            said(&host, "all").await,
            [
                "Nothing is running here. lead's #3 is queued in developer's chat.",
                "Nothing is running here. developer's #1 is queued in its own chat. \
                 developer's #2 is queued in incidents's chat. lead's #3 is queued in \
                 developer's chat. developer's #4 is queued on card #80.",
            ]
        );
        for id in ["a", "b", "c"] {
            assert_eq!(status(&host, id).await, RunStatus::Queued, "{id}");
        }
    }

    /// A workflow at a check has no run going, and still isn't stopped: the
    /// line says so rather than that nothing is running.
    #[tokio::test]
    async fn a_workflow_no_bot_works_on_now_is_named_too() {
        let (_home, daemon, host) = forged_with_factory().await;
        queued(&host, &[("a", "developer", "all")]).await;
        let made = host.write(2, |tx| {
            let new = NewWorkflowRun {
                id: "w",
                number: workflow_runs::number(tx)?,
                workflow: "two",
                version: 1,
                config_snapshot: "snap",
                inputs: &serde_json::Value::Null,
                channel: "all",
                project: "app",
                card: None,
                worktree: None,
                authorization: Authorization::YouConfirmed,
                chain: None,
                budget_tokens: 1000,
                routine: None,
            };
            workflow_runs::insert(tx, new)
        });
        made.await.expect("a workflow run");
        for whom in [
            Stop::Everyone,
            Stop::Everyone,
            Stop::Bots(vec!["lead".into()]),
        ] {
            let of = going(&host, "all", whom).await;
            of.stop(&daemon, &host).await.expect("stopped");
        }
        let on = "The workflow `two` goes on: `forge workflow cancel 1` stops it.";
        assert_eq!(
            said(&host, "all").await,
            [
                format!("Stopped 1 run: developer #1. {on}"),
                on.to_string(),
                "Nothing is running here.".to_string(),
            ]
        );
    }

    #[tokio::test]
    async fn only_a_few_runs_elsewhere_are_named() {
        let (_home, _daemon, host) = forged_with_factory().await;
        let new = &[
            ("a", "lead", "incidents"),
            ("b", "lead", "incidents"),
            ("c", "lead", "incidents"),
            ("d", "lead", "incidents"),
            ("e", "lead", "incidents"),
            ("f", "lead", "incidents"),
            ("g", "lead", "incidents"),
        ];
        queued(&host, new).await;
        let mut of = going(&host, "all", Stop::Everyone).await;
        let line = of.came_of_it(&[]);
        assert_eq!(line.matches("in incidents's chat.").count(), 5, "{line}");
        assert!(line.ends_with(" 2 more are running elsewhere."), "{line}");
        of.elsewhere.pop();
        let line = of.came_of_it(&[]);
        assert!(line.ends_with(" 1 more is running elsewhere."), "{line}");
    }
}
