//! A bot's question to you (spec §5.5): it's answered with one of its
//! choices or your own words (`question.answer`), never allowed or denied.
//! The run that asked then goes on by itself, with what you said.

use super::super::{Failure, admitting, host};
use super::{as_shown, find, kept_words, redactor_for};
use crate::asks;
use crate::daemon::Daemon;
use crate::host::post_approval_notice;
use forge_core::approval::{ApprovalStatus, Ask, Notice, QuestionAsk, Resolution, Said, Via};
use forge_core::caller::Caller;
use forge_core::redact::Redactor;
use forge_core::text::Lines;
use forge_proto::{Answered, QuestionAnswerParams, code};
use forge_store::{StoreError, approvals, runs};
use std::sync::Arc;

/// Answer a question, as you did on `by`: with a choice or your words, once.
/// From a phone it's no other than from this Mac, and needs no signature
/// (docs/spec-relay.md §7.3).
pub async fn answer(
    daemon: &Arc<Daemon>,
    p: QuestionAnswerParams,
    by: Caller,
) -> Result<Answered, Failure> {
    admitting(daemon)?;
    let host = host(daemon, p.factory.as_deref())?;
    let id = p.id;
    let (approval, run) = find(&host, id).await?;
    let Ask::Question(question) = &approval.ask else {
        return Err(Failure::invalid(format!(
            "approval {id} isn't a question; resolve it"
        )));
    };
    let secrets = redactor_for(daemon, run.as_ref()).await;
    let said = read(&p, question, &secrets)?;
    let Some(run) = run else {
        return Err(Failure::new(
            code::INTERNAL,
            format!("the run that asked question {id} is gone"),
        ));
    };
    let notice = asks::question::answered(&run.bot, question, &said, &secrets);
    let notice_id = daemon.ids.new_uuid().to_string();
    let waiting = host
        .write(daemon.now_ms(), move |tx| {
            // Read where the answer is taken: another may have come first,
            // or the run have been stopped.
            let still = approvals::get(tx.conn(), approval.id)?;
            if still.is_none_or(|asked| asked.status != ApprovalStatus::Pending) {
                return Err(StoreError::Conflict(already(id)));
            }
            let waiting = runs::waiting(tx, &run.id)?;
            let via = Via::of(by);
            approvals::answer_from(tx, approval.id, &Resolution::said(said), via.as_ref())?;
            let about = Notice::Answers { id: approval.id };
            let (channel, by) = (&waiting.channel, Some(waiting.id.as_str()));
            // It quotes the bot's choice: bot trust.
            post_approval_notice(tx, &notice_id, channel, &notice, by, "bot", &about)?;
            Ok(waiting)
        })
        .await?;
    // To the session holding the call open, else a new task.
    if !host.deliver(&waiting.id) {
        crate::runs::spawn(Arc::clone(daemon), Arc::clone(&host), waiting);
    }
    Ok(Answered {})
}

/// What `p` answers `question`, as it's kept: a choice it has, or your words
/// without `secrets`.
fn read(
    p: &QuestionAnswerParams,
    question: &QuestionAsk,
    secrets: &Redactor,
) -> Result<Said, Failure> {
    match (p.choice, p.text.as_deref().map(str::trim)) {
        (Some(n), None) => {
            let choice = usize::try_from(n)
                .ok()
                .filter(|n| question.choice(*n).is_some());
            choice
                .map(Said::Choice)
                .ok_or_else(|| Failure::invalid(format!("question {} has no choice {n}", p.id)))
        }
        (None, Some("")) => Err(Failure::invalid("the words are empty; say your answer")),
        (None, Some(words)) => kept_words(words, secrets).map(Said::Text),
        (None, None) | (Some(_), Some(_)) => Err(Failure::invalid(
            "answer with a choice or with words, not both",
        )),
    }
}

fn already(id: u64) -> String {
    format!("question {id} is already answered")
}

/// Why `approval.resolve` does nothing with the question `id`.
pub(super) fn isnt_resolved(id: u64) -> Failure {
    Failure::invalid(format!(
        "approval {id} is a question; answer it with pixelbots approval answer {id}"
    ))
}

/// A question as clients see it: its lines kept, a choice on one.
pub(super) fn info(q: &QuestionAsk, secrets: &Redactor) -> forge_proto::QuestionAsk {
    let line = |text: &str| as_shown(text, Lines::One, secrets);
    forge_proto::QuestionAsk {
        about: line(&q.about),
        question: as_shown(&q.question, Lines::Many, secrets),
        choices: q.choices.iter().map(|choice| line(choice)).collect(),
        tainted: q.tainted,
    }
}

/// What you answered, as clients see it.
pub(super) fn said_info(said: &Said, secrets: &Redactor) -> forge_proto::Said {
    match said {
        Said::Choice(n) => forge_proto::Said::Choice(u32::try_from(*n).unwrap_or(u32::MAX)),
        Said::Text(words) => forge_proto::Said::Text(as_shown(words, Lines::Many, secrets)),
    }
}
