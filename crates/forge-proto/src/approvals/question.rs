//! A bot's question to you (spec §5.5), and your answer
//! (`question.answer`).

use serde::{Deserialize, Serialize};

/// A bot's question, which its run waits for your answer to. It takes no
/// `approval.resolve`: `question.answer` answers it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuestionAsk {
    /// What it's about, in a few words for a list.
    pub about: String,
    /// The question, with its lines.
    pub question: String,
    /// The answers to pick from, none for an open question: the first is 1.
    #[serde(default)]
    pub choices: Vec<String>,
    /// Whether the run had read content from outside when it asked: the
    /// question may be that content's, so no secret belongs in its answer.
    pub tainted: bool,
}

/// What you answered a question.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Said {
    /// One of its choices, the first being 1.
    Choice(u32),
    /// Your own words.
    Text(String),
}

/// Your answer to a bot's question: a choice or your words, one of the two.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuestionAnswerParams {
    #[serde(default)]
    pub factory: Option<String>,
    pub id: u64,
    /// One of its choices, the first being 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub choice: Option<u32>,
    /// Your own words, at most 4,000 characters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

impl QuestionAnswerParams {
    /// The answer `said` to the question `id`.
    pub fn new(factory: Option<String>, id: u64, said: Said) -> Self {
        let (choice, text) = match said {
            Said::Choice(n) => (Some(n), None),
            Said::Text(words) => (None, Some(words)),
        };
        Self {
            factory,
            id,
            choice,
            text,
        }
    }
}

/// What `question.answer` replies: nothing but that it's taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[expect(
    clippy::empty_structs_with_brackets,
    reason = "without them it's `null` on the wire, not `{}`"
)]
pub struct Answered {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{on_the_wire, refused};
    use crate::{Ask, method, phone};
    use serde_json::json;

    #[test]
    fn a_question_is_an_ask_with_its_choices() {
        let ask = Ask::Question(QuestionAsk {
            about: "which mock to build".into(),
            question: "A or B?".into(),
            choices: vec!["A, in the toolbar".into(), "B".into()],
            tainted: false,
        });
        let wire = json!({ "kind": "question", "about": "which mock to build",
            "question": "A or B?", "choices": ["A, in the toolbar", "B"], "tainted": false });
        on_the_wire(&ask, &wire);
        let mut more = wire;
        more["answer"] = json!("A");
        refused::<Ask>(more);
        refused::<Ask>(json!({ "kind": "question", "about": "a", "question": "q",
            "choices": [] }));
    }

    #[test]
    fn an_answer_is_a_choice_or_words() {
        let choice = QuestionAnswerParams::new(None, 812, Said::Choice(2));
        on_the_wire(&choice, &json!({ "factory": null, "id": 812, "choice": 2 }));
        let words = QuestionAnswerParams::new(None, 812, Said::Text("B".into()));
        on_the_wire(&words, &json!({ "factory": null, "id": 812, "text": "B" }));
        on_the_wire(&Said::Choice(2), &json!({ "choice": 2 }));
        on_the_wire(&Said::Text("B".into()), &json!({ "text": "B" }));
        on_the_wire(&Answered {}, &json!({}));
        for bad in [
            json!({ "choice": 1 }),
            json!({ "id": 812, "choice": -1 }),
            json!({ "id": 812, "choice": "B" }),
            json!({ "id": 812, "answer": "once" }),
        ] {
            refused::<QuestionAnswerParams>(bad);
        }
    }

    /// It reads one with `approval.list`. Answering joins what a phone may
    /// call with the step that builds it there (the relay's spec, §5.4).
    #[test]
    fn a_paired_phone_may_not_answer_a_question_yet() {
        assert_eq!(phone::access(method::QUESTION_ANSWER), None);
    }
}
