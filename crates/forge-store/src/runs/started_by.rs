//! What starts a run, and what the run has from it: whose chain it's in,
//! and the message, card, routine or workflow run it's of.

use super::Run;
use crate::workflow_runs::WorkflowRun;

/// What starts a run.
#[derive(Debug, Clone, Copy)]
pub enum StartedBy<'a> {
    /// This message, which asks its bot where it's posted: yours, or a
    /// bot's you approved.
    Message(&'a str),
    /// The lead's optional report: no asking message, card or routine.
    Report,
    /// What this run, which has ended, left the lead: the lead's run that
    /// passes it on. It works on no card, whatever that one did.
    Findings(&'a Run),
    /// The card it works on.
    Card {
        number: i64,
        /// Yours that asked for the work, unless the card's move did.
        message: Option<&'a str>,
        /// The run whose bot put the card there.
        by: Option<&'a Run>,
    },
    /// A question of this run.
    Question(&'a Run),
    /// A routine picked this card as its bot's own work.
    Backlog { number: i64, routine: &'a str },
    Routine {
        name: &'a str,
        /// The commit its snapshot is of: see [`Run::at_commit`].
        commit: Option<&'a str>,
        /// The run that did what the routine waits for.
        by: Option<&'a Run>,
    },
    /// The workflow run it's a step of, whose chain it's in, at its depth:
    /// workflow steps aren't subject to the depth cap (spec §9.2).
    Step(&'a WorkflowRun),
}

/// Where a run is among those that led to each other.
#[derive(Debug)]
pub(super) struct Chain<'a> {
    pub root: &'a str,
    pub parent: Option<&'a str>,
    pub depth: i64,
}

impl<'a> StartedBy<'a> {
    /// The chain of the run `id`, started by this.
    pub(super) fn chain(self, id: &'a str) -> Chain<'a> {
        if let Self::Step(workflow) = self {
            return Chain {
                root: &workflow.root_id,
                parent: None,
                depth: workflow.depth,
            };
        }
        self.parent().map_or(
            Chain {
                root: id,
                parent: None,
                depth: 0,
            },
            |parent| Chain {
                root: &parent.root_id,
                parent: Some(&parent.id),
                depth: parent.depth + 1,
            },
        )
    }

    /// The run that led to it.
    fn parent(self) -> Option<&'a Run> {
        match self {
            Self::Question(run) | Self::Findings(run) => Some(run),
            Self::Card { by, .. } | Self::Routine { by, .. } => by,
            Self::Message(_) | Self::Report | Self::Step(_) | Self::Backlog { .. } => None,
        }
    }

    pub(super) fn message(self) -> Option<&'a str> {
        match self {
            Self::Message(message) => Some(message),
            Self::Card { message, .. } => message,
            Self::Question(_)
            | Self::Findings(_)
            | Self::Report
            | Self::Routine { .. }
            | Self::Step(_)
            | Self::Backlog { .. } => None,
        }
    }

    /// The card it works on; a question about one doesn't.
    pub(super) fn card(self) -> Option<i64> {
        match self {
            Self::Card { number, .. } | Self::Backlog { number, .. } => Some(number),
            Self::Step(workflow) => workflow.card,
            Self::Message(_)
            | Self::Report
            | Self::Question(_)
            | Self::Findings(_)
            | Self::Routine { .. } => None,
        }
    }

    /// The routine, or that of the run that led to it.
    pub(super) fn routine(self) -> Option<&'a str> {
        match self {
            Self::Routine { name, .. } | Self::Backlog { routine: name, .. } => Some(name),
            _ => self.parent()?.routine.as_deref(),
        }
    }

    pub(super) fn commit(self) -> Option<&'a str> {
        match self {
            Self::Routine { commit, .. } => commit,
            _ => None,
        }
    }

    /// The workflow run, or that of the run that led to it. Passing on what a
    /// step found out is none of the workflow's work, nor of its budget.
    pub(super) fn workflow_run(self) -> Option<&'a str> {
        match self {
            Self::Step(workflow) => Some(&workflow.id),
            Self::Findings(_) => None,
            _ => self.parent()?.workflow_run.as_deref(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::new_run;
    use super::super::{NewRun, insert};
    use super::*;
    use crate::testing::store;
    use forge_core::run::RunMode;

    /// What a routine's run leads to is the routine's too, one deeper in
    /// the same chain; its commit, and a card's message, are the run's own.
    #[tokio::test]
    async fn what_a_run_leads_to_is_in_its_chain_and_of_its_routine() {
        let (_dir, store) = store().await;
        let made = store.write(5, |tx| {
            let mut started = |id, started_by| {
                let new = NewRun {
                    started_by,
                    ..new_run(id)
                };
                insert(tx, new)
            };
            let routine = started(
                "routine",
                StartedBy::Routine {
                    name: "nightly",
                    commit: Some("abc"),
                    by: None,
                },
            )?;
            let card = started(
                "card",
                StartedBy::Card {
                    number: 3,
                    message: Some("m"),
                    by: Some(&routine),
                },
            )?;
            let question = started("question", StartedBy::Question(&card))?;
            let mut step = card.clone();
            step.workflow_run = Some("w".into());
            let passes = started("passes", StartedBy::Findings(&step))?;
            assert_eq!(passes.workflow_run, None, "it's no part of the workflow");
            Ok([routine, card, question, passes])
        });
        let ([routine, card, question, passes], _) = made.await.unwrap();
        for (run, parent, depth) in [
            (&routine, None, 0),
            (&card, Some("routine"), 1),
            (&question, Some("card"), 2),
            (&passes, Some("card"), 2),
        ] {
            let chain = (run.root_id.as_str(), run.parent_id.as_deref(), run.depth);
            assert_eq!(chain, ("routine", parent, depth), "{}", run.id);
            assert_eq!(run.routine.as_deref(), Some("nightly"), "{}", run.id);
        }
        let own = |run: &Run| {
            let (message, commit) = (run.trigger_message.clone(), run.at_commit.clone());
            (run.card, message, commit)
        };
        assert_eq!(own(&routine), (None, None, Some("abc".into())));
        assert_eq!(own(&card), (Some(3), Some("m".into()), None));
        assert_eq!(own(&question), (None, None, None));
        assert_eq!(own(&passes), (None, None, None));
    }

    /// Three kinds of roll call, told apart by what started them.
    #[tokio::test]
    async fn a_report_and_a_run_that_passes_findings_on_are_never_taken_for_each_other() {
        let (_dir, store) = store().await;
        let made = store.write(5, |tx| {
            let source = insert(tx, new_run("source"))?;
            let mut kind = |id, mode, started_by| {
                let new = NewRun {
                    mode,
                    started_by,
                    ..new_run(id)
                };
                let run = insert(tx, new)?;
                Ok::<_, crate::StoreError>((run.is_report(), run.passes_findings_on()))
            };
            let roll_call = RunMode::RollCall;
            Ok([
                kind("yours", roll_call, StartedBy::Message("m"))?,
                kind("report", roll_call, StartedBy::Report)?,
                kind("passes", roll_call, StartedBy::Findings(&source))?,
                kind("asked", RunMode::Question, StartedBy::Question(&source))?,
            ])
        });
        let expected = [(false, false), (true, false), (false, true), (false, false)];
        assert_eq!(made.await.unwrap().0, expected);
    }
}
