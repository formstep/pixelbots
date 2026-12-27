//! A bot's question to you (spec §5.5), as clients see it: it's answered
//! with one of its choices or your own words, never allowed or denied.

use super::super::Failure;
use super::as_shown;
use forge_core::approval::{QuestionAsk, Said};
use forge_core::redact::Redactor;
use forge_core::text::Lines;

/// Why `approval.resolve` does nothing with the question `id`.
pub(super) fn isnt_resolved(id: u64) -> Failure {
    Failure::invalid(format!(
        "approval {id} is a question; answer it with question.answer"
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
