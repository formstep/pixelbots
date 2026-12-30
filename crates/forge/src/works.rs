//! Where a card's work is, in words (spec §7.1), the same in the TUI and
//! the CLI.
//!
//! First how its copy will differ from any other, then its branch and how
//! much that changed, then the commit it came in as; or why it's done in
//! your checkout.

use crate::cards::ended;
use crate::text::{one_line, tilde_home};
use forge_proto::{
    CardColumn, CardCopy, CardInfo, CardWorks, CopyToCome, FilesChanged, WorkflowStatus,
};

/// Facts on where the work of `card` is, one to a phrase; none once a card
/// that was worked on in your checkout is done.
pub fn facts(card: &CardInfo, works: &CardWorks) -> Vec<String> {
    let done = card.column == CardColumn::Done;
    match works {
        CardWorks::GetsCopy(copy) => to_come(copy),
        CardWorks::Copy(copy) => in_copy(card, copy),
        CardWorks::Checkout { .. } if done => Vec::new(),
        CardWorks::Checkout { folder, why } => vec![format!(
            "works in {}, your checkout: {}",
            one_line(&tilde_home(folder)),
            one_line(why)
        )],
    }
}

/// The facts on `card` while you're asked whether it's done: how to try
/// what's in its copy, and what was brought along for that.
pub fn to_try(card: &CardInfo, works: &CardWorks) -> Vec<String> {
    match works {
        CardWorks::Copy(copy) if copy.folder.is_some() && !copy.is_in => {
            let there = vec![
                one_line(&copy.branch),
                format!("`cd \"$(forge card folder {})\"`", card.number),
            ];
            there.into_iter().chain(with(&copy.brings)).collect()
        }
        _ => facts(card, works),
    }
}

fn to_come(copy: &CopyToCome) -> Vec<String> {
    let gets = [format!("gets a copy of {}", one_line(&copy.onto))].into_iter();
    let gets = gets.chain(without(copy.left_out));
    gets.chain(with(&copy.brings)).collect()
}

fn in_copy(card: &CardInfo, copy: &CardCopy) -> Vec<String> {
    let known = copy.changed.map(changed);
    if copy.is_in {
        let onto = one_line(&copy.onto);
        let came = match copy.merged.as_deref() {
            Some(commit) => format!("merged into {onto} as {}", short(commit)),
            None => format!("in {onto}"),
        };
        return [came].into_iter().chain(known).collect();
    }
    let mut facts = vec![one_line(&copy.branch)];
    let done = card.column == CardColumn::Done;
    let to_pull = copy.by_pull_request && !is_worked_on(card);
    let goes_on = !done && !to_pull && card.coming.is_none() && copy.folder.is_some();
    match copy.changed {
        Some(some) if goes_on && some.files > 0 => {
            facts.push(format!("{} so far", changed(some)));
        }
        Some(_) => facts.extend(known),
        None if is_worked_on(card) => {}
        None => facts.push("what changed can't be read".into()),
    }
    if to_pull {
        facts.push("comes in as a pull request".into());
    } else if goes_on {
        facts.extend(without(copy.left_out));
    } else if copy.folder.is_none() && !done {
        facts.push("its copy is made again when work goes on".into());
    }
    facts
}

/// A commit as Git shows one.
pub fn short(commit: &str) -> String {
    one_line(commit).chars().take(7).collect()
}

/// What a copy `brings` along of what Git ignores, if anything. That the rest
/// isn't there is so for every card, and isn't said.
fn with(brings: &[String]) -> Option<String> {
    let names: Vec<String> = brings.iter().map(|name| one_line(name)).collect();
    (!names.is_empty()).then(|| format!("with {}", names.join(", ")))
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
        Some(CardWorks::GetsCopy(_)) | None => Err(format!(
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
    use forge_proto::{
        CardComing, CardPriority, CardRun, ComingNow, RunStatus, Standing, YourFiles,
    };

    fn card(column: CardColumn, run: Option<RunStatus>) -> CardInfo {
        CardInfo {
            number: 80,
            project: "shop".into(),
            column,
            standing: None,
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
                standing: Standing::Working,
            }),
            waits_for: Vec::new(),
            workflow: None,
            workflow_run: None,
            coming: None,
            on_no_branch: None,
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
            brings: Vec::new(),
            is_in: false,
            merged: None,
            by_pull_request: false,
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
        let mut coming = ended.clone();
        coming.coming = Some(CardComing {
            onto: "main".into(),
            folder: "/shop".into(),
            files: YourFiles::Along,
            now: ComingNow::After(79),
        });
        let is_in = CardCopy {
            is_in: true,
            merged: Some("3f6f845aa1".into()),
            ..gone.clone()
        };
        let was_in = CardCopy {
            merged: None,
            ..is_in.clone()
        };
        let by_pull_request = CardCopy {
            by_pull_request: true,
            ..copy()
        };
        for (card, copy, expected) in [
            (
                &ended,
                copy(),
                "forge/card-80 · 3 files +156 -5 so far · without 2 files you changed",
            ),
            (
                &working,
                copy(),
                "forge/card-80 · 3 files +156 -5 so far · without 2 files you changed",
            ),
            (&coming, copy(), "forge/card-80 · 3 files +156 -5"),
            (&working, unknown.clone(), "forge/card-80"),
            (
                &card(CardColumn::Done, None),
                is_in,
                "merged into main as 3f6f845 · 3 files +156 -5",
            ),
            (
                &card(CardColumn::Done, None),
                was_in,
                "in main · 3 files +156 -5",
            ),
            (
                &ended,
                by_pull_request,
                "forge/card-80 · 3 files +156 -5 · comes in as a pull request",
            ),
            (
                &ended,
                nothing,
                "forge/card-80 · nothing changed yet · without 1 file you changed",
            ),
            (
                &ended,
                unknown,
                "forge/card-80 · what changed can't be read",
            ),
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

    /// Before it starts, and while you're asked whether it's done, a card
    /// says what's different about its copy, not what's so for all.
    #[test]
    fn a_card_says_what_its_copy_lacks_of_yours_and_what_was_brought_along() {
        let ready = card(CardColumn::Ready, None);
        for (left_out, brings, expected) in [
            (
                2,
                vec![],
                "gets a copy of main · without 2 files you changed",
            ),
            (0, vec![], "gets a copy of main"),
            (
                0,
                vec![".env".into(), "certs".into()],
                "gets a copy of main · with .env, certs",
            ),
            (
                1,
                vec![".env".into()],
                "gets a copy of main · without 1 file you changed · with .env",
            ),
        ] {
            let works = CardWorks::GetsCopy(CopyToCome {
                onto: "main".into(),
                left_out,
                brings,
            });
            assert_eq!(facts(&ready, &works).join(" · "), expected);
        }
        let ended = card(CardColumn::InProgress, Some(RunStatus::Completed));
        assert_eq!(
            to_try(&ended, &CardWorks::Copy(copy())).join(" · "),
            "forge/card-80 · `cd \"$(forge card folder 80)\"`"
        );
        let brought = CardWorks::Copy(CardCopy {
            brings: vec![".env".into()],
            ..copy()
        });
        assert_eq!(
            to_try(&ended, &brought).join(" · "),
            "forge/card-80 · `cd \"$(forge card folder 80)\"` · with .env"
        );
        let gone = CardWorks::Copy(CardCopy {
            folder: None,
            ..copy()
        });
        assert_eq!(to_try(&ended, &gone), facts(&ended, &gone), "no `cd` to it");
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
