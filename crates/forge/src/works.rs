//! Where a card's work is, in words (spec §7.1), the same in the TUI and
//! the CLI: its branch, how much that changed and what its copy lacks, or
//! why it's done in your checkout.

use crate::cards::ended;
use crate::text::{one_line, tilde_home};
use forge_proto::{CardColumn, CardCopy, CardInfo, CardWorks, FilesChanged, WorkflowStatus};

/// Facts on where the work of `card` is, one to a phrase; none once a card
/// that was worked on in your checkout is done.
pub fn facts(card: &CardInfo, works: &CardWorks) -> Vec<String> {
    let done = card.column == CardColumn::Done;
    let copy = match works {
        CardWorks::Copy(copy) => copy,
        CardWorks::Checkout { .. } if done => return Vec::new(),
        CardWorks::Checkout { folder, why } => {
            let folder = one_line(&tilde_home(folder));
            return vec![format!(
                "works in {folder}, your checkout: {}",
                one_line(why)
            )];
        }
    };
    let mut facts = vec![one_line(&copy.branch)];
    // While a run goes on it's what the last one left.
    facts.extend(copy.changed.filter(|_| !is_worked_on(card)).map(changed));
    match &copy.folder {
        Some(_) => facts.extend(without(copy.left_out)),
        None if done => {}
        None => facts.push("its copy is made again when work goes on".into()),
    }
    facts
}

/// `3 files +156 -5`, or that nothing changed.
pub fn changed(changed: FilesChanged) -> String {
    let FilesChanged {
        files,
        added,
        removed,
    } = changed;
    match files {
        0 => "nothing changed yet".into(),
        1 => format!("1 file +{added} -{removed}"),
        _ => format!("{files} files +{added} -{removed}"),
    }
}

fn without(left_out: u32) -> Option<String> {
    match left_out {
        0 => None,
        1 => Some("without 1 file you changed".into()),
        files => Some(format!("without {files} files you changed")),
    }
}

/// The folder of a card's copy, or why it has none now.
pub fn folder(number: u64, works: Option<&CardWorks>) -> Result<&str, String> {
    match works {
        Some(CardWorks::Copy(CardCopy {
            folder: Some(folder),
            ..
        })) => Ok(folder),
        Some(CardWorks::Copy(copy)) => Err(format!(
            "the copy of card #{number} is removed, and made again when work goes on; its work is \
             on the branch `{}`",
            one_line(&copy.branch)
        )),
        Some(CardWorks::Checkout { folder, why }) => Err(format!(
            "card #{number} has no copy: it works in {}, your checkout: {}",
            one_line(folder),
            one_line(why)
        )),
        None => Err(format!(
            "card #{number} has no copy yet: it gets one when its work begins"
        )),
    }
}

/// Whether a run or a workflow run on `card` hasn't ended.
fn is_worked_on(card: &CardInfo) -> bool {
    let run = card.run.as_ref();
    let workflow = card.workflow_run.as_ref();
    run.is_some_and(|run| !ended(run.status)) || workflow.is_some_and(|run| !is_over(run.status))
}

/// Whether a workflow run is over: it goes on neither by itself nor by your
/// answer.
pub fn is_over(status: WorkflowStatus) -> bool {
    matches!(
        status,
        WorkflowStatus::Completed | WorkflowStatus::Failed | WorkflowStatus::Cancelled
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_proto::{CardPriority, CardRun, RunStatus};

    fn card(column: CardColumn, run: Option<RunStatus>) -> CardInfo {
        CardInfo {
            number: 80,
            project: "shop".into(),
            column,
            place: None,
            title: "Export".into(),
            description: String::new(),
            priority: CardPriority::Normal,
            labels: Vec::new(),
            assignee: None,
            due: None,
            blocked_by: Vec::new(),
            version: 1,
            created_by: forge_proto::Actor::You,
            created_at_ms: 0,
            updated_at_ms: 0,
            run: run.map(|status| CardRun {
                number: 7,
                bot: "developer".into(),
                status,
                wait_reason: None,
            }),
            waits_for: Vec::new(),
            workflow: None,
            workflow_run: None,
        }
    }

    fn copy() -> CardCopy {
        CardCopy {
            branch: "forge/card-80".into(),
            onto: "main".into(),
            folder: Some("/data/card-80".into()),
            changed: Some(FilesChanged {
                files: 3,
                added: 156,
                removed: 5,
            }),
            left_out: 2,
            left_out_names: vec!["a.rs".into(), "b.rs".into()],
            not_committed: None,
        }
    }

    #[test]
    fn a_card_says_where_its_work_is() {
        let says = |card: &CardInfo, copy: CardCopy| {
            let facts = facts(card, &CardWorks::Copy(copy));
            facts.join(" · ")
        };
        let ended = card(CardColumn::InProgress, Some(RunStatus::Completed));
        let working = card(CardColumn::InProgress, Some(RunStatus::Running));
        let gone = CardCopy {
            folder: None,
            ..copy()
        };
        let nothing = CardCopy {
            changed: Some(FilesChanged::default()),
            left_out: 1,
            ..copy()
        };
        let unknown = CardCopy {
            changed: None,
            left_out: 0,
            ..copy()
        };
        for (card, copy, expected) in [
            (
                &ended,
                copy(),
                "forge/card-80 · 3 files +156 -5 · without 2 files you changed",
            ),
            (
                &working,
                copy(),
                "forge/card-80 · without 2 files you changed",
            ),
            (
                &ended,
                nothing,
                "forge/card-80 · nothing changed yet · without 1 file you changed",
            ),
            (&ended, unknown, "forge/card-80"),
            (
                &ended,
                gone.clone(),
                "forge/card-80 · 3 files +156 -5 · its copy is made again when work goes on",
            ),
            (
                &card(CardColumn::Done, None),
                gone,
                "forge/card-80 · 3 files +156 -5",
            ),
        ] {
            assert_eq!(says(card, copy), expected);
        }
        let checkout = CardWorks::Checkout {
            folder: "/code/shop".into(),
            why: "it uses Git LFS".into(),
        };
        let there = "works in /code/shop, your checkout: it uses Git LFS";
        assert_eq!(facts(&ended, &checkout), [there]);
        assert!(facts(&card(CardColumn::Done, None), &checkout).is_empty());
    }

    #[test]
    fn only_a_copy_thats_there_has_a_folder() {
        let there = CardWorks::Copy(copy());
        assert_eq!(folder(80, Some(&there)), Ok("/data/card-80"));
        let gone = CardWorks::Copy(CardCopy {
            folder: None,
            ..copy()
        });
        let checkout = CardWorks::Checkout {
            folder: "/code/shop".into(),
            why: "copies are off for shop".into(),
        };
        for (works, says) in [
            (Some(&gone), "on the branch `forge/card-80`"),
            (Some(&checkout), "copies are off for shop"),
            (None, "it gets one when its work begins"),
        ] {
            let why = folder(80, works).expect_err(says);
            assert!(why.contains(says), "{why}");
        }
    }
}
