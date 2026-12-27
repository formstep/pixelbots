//! What a run has asked you (spec §5.5): it asks one question at a time,
//! and only so many.

use crate::Result;
use rusqlite::Connection;

/// The questions a run has asked you.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Questions {
    /// How many, whatever came of them.
    pub asked: u32,
    /// Whether one still waits for your answer.
    pub waits: bool,
}

/// What `run_id` has asked you so far.
pub fn questions(conn: &Connection, run_id: &str) -> Result<Questions> {
    Ok(conn.query_row(
        "SELECT COUNT(*), COALESCE(SUM(status = 'pending'), 0) > 0
         FROM approvals WHERE run_id = ?1 AND kind = 'question'",
        [run_id],
        |r| {
            Ok(Questions {
                asked: r.get(0)?,
                waits: r.get(1)?,
            })
        },
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::approvals::{self, NewApproval};
    use crate::runs;
    use crate::testing::{insert_run, store};
    use forge_core::approval::{ApprovalStatus, Ask, BudgetAsk, QuestionAsk, Resolution, Said};
    use forge_core::budget::Exhausted;
    use forge_core::run::{RunStatus, WaitReason};

    fn question() -> Ask {
        Ask::Question(QuestionAsk {
            about: "which mock to build".into(),
            question: "A or B?".into(),
            choices: vec!["A".into(), "B".into()],
            tainted: true,
        })
    }

    fn new<'a>(run: &'a str, ask: &'a Ask) -> NewApproval<'a> {
        NewApproval {
            ask,
            run_id: Some(run),
            call_key: None,
            requested_by: "designer",
            channel: Some("all"),
        }
    }

    #[tokio::test]
    async fn a_runs_questions_are_counted_and_no_other_ask() {
        let (_dir, store) = store().await;
        let budget = Ask::Budget(BudgetAsk {
            budget: Exhausted::Tokens,
            reached: "r".into(),
            more: "m".into(),
        });
        let (seen, _) = store
            .write(5, move |tx| {
                insert_run(tx, "r")?;
                insert_run(tx, "other")?;
                let mut seen = vec![questions(tx.conn(), "r")?];
                approvals::ask(tx, new("r", &budget))?;
                approvals::ask(tx, new("other", &question()))?;
                seen.push(questions(tx.conn(), "r")?);
                let asked = approvals::ask(tx, new("r", &question()))?;
                seen.push(questions(tx.conn(), "r")?);
                approvals::answer(tx, asked.id, &Resolution::said(Said::Choice(2)), "you")?;
                seen.push(questions(tx.conn(), "r")?);
                Ok(seen)
            })
            .await
            .expect("written");
        let of = |asked, waits| Questions { asked, waits };
        assert_eq!(
            seen,
            [of(0, false), of(0, false), of(1, true), of(1, false)]
        );
    }

    /// As it was asked and answered; one nobody answered ends with its run.
    #[tokio::test]
    async fn a_question_reads_back_with_its_answer_and_ends_with_its_run() {
        let (_dir, store) = store().await;
        let said = Said::Text("B, but smaller".into());
        let answer = Resolution::said(said.clone());
        let ((answered, open), _) = store
            .write(5, move |tx| {
                insert_run(tx, "r")?;
                runs::set_status(tx, "r", RunStatus::Running, None, None)?;
                let first = approvals::ask(tx, new("r", &question()))?;
                approvals::answer(tx, first.id, &answer, "you")?;
                let open = approvals::ask(tx, new("r", &question()))?;
                runs::set_status(tx, "r", RunStatus::Waiting, Some(WaitReason::You), None)?;
                runs::set_status(tx, "r", RunStatus::Cancelled, None, None)?;
                Ok((first.id, open.id))
            })
            .await
            .expect("written");
        let read = async |id| {
            let read = store.read(move |c| approvals::get(c, id)).await;
            read.expect("read").expect("the ask")
        };
        let answered = read(answered).await;
        assert_eq!(answered.ask, question());
        assert_eq!(answered.status, ApprovalStatus::Approved);
        assert_eq!(answered.resolution, Some(Resolution::said(said)));
        assert_eq!(read(open).await.status, ApprovalStatus::Expired);
    }
}
