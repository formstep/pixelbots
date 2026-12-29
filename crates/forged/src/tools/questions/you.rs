//! `ask_you`: a bot asks you something and its run waits for your answer
//! (spec §5.5), a choice or your own words. It changes nothing by itself, so
//! a run that has read untrusted content may ask too.

use crate::context::fenced;
use crate::tools::Outcome;
use forge_core::approval::{ApprovalStatus, Ask, MAX_QUESTIONS, Said};
use forge_core::redact::Redactor;
use forge_store::approvals::{Approval, Questions};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AskYouArgs {
    pub about: String,
    pub question: String,
    #[serde(default)]
    pub choices: Vec<String>,
}

/// What a run is told that asks while a question of its own waits.
pub const ALREADY_ASKED: &str = "Nothing was asked: you already asked; wait for the answer.";

/// What the model is told about `ask_you`.
pub fn spec() -> (&'static str, Value) {
    (
        "Ask the person a question and wait for their answer. Use it for a decision that is \
         theirs and that you can't go on without, not for what you can find out yourself or \
         what another bot knows (ask_bot). Give up to four choices when the answer is one of a \
         few; they can always answer in their own words instead. Your run waits until they \
         answer, which can take hours.",
        json!({
            "type": "object",
            "properties": {
                "about": {
                    "type": "string",
                    "description": "What the question is about, in a few words for a list, such as \"which mock to build\". At most 60 characters."
                },
                "question": {
                    "type": "string",
                    "description": "The question, with what they need to know to decide. At most 2000 characters."
                },
                "choices": {
                    "type": "array",
                    "maxItems": 4,
                    "items": { "type": "string" },
                    "description": "Up to four answers to pick from, each at most 80 characters. Leave it out for an open question."
                }
            },
            "required": ["about", "question"],
            "additionalProperties": false
        }),
    )
}

/// Whether a run that asked `so_far` may ask you another question; the
/// error is what its bot is told.
pub fn may_ask(so_far: Questions) -> Result<(), String> {
    if so_far.waits {
        return Err(ALREADY_ASKED.into());
    }
    if so_far.asked >= MAX_QUESTIONS {
        return Err(format!(
            "Nothing was asked: you've asked {MAX_QUESTIONS} questions in this run; decide \
             yourself, or finish and say what's open."
        ));
    }
    Ok(())
}

/// What the bot is told you answered `asked`, a question of its own; `None`
/// where you didn't. A choice is said in its own words: they're the bot's.
/// Yours are fenced, so what you quote in them reads as nothing else, once
/// they're cleared of `secrets`.
pub fn told(asked: &Approval, secrets: &Redactor) -> Option<Outcome> {
    let (ApprovalStatus::Approved, Ask::Question(question)) = (asked.status, &asked.ask) else {
        return None;
    };
    Some(match asked.resolution.as_ref()?.said.as_ref()? {
        Said::Choice(n) => Outcome::done(format!("They picked: {}", question.choice(*n)?), None),
        Said::Text(words) => {
            let words = fenced("answer", &secrets.redact(words));
            Outcome::wrapped(format!("They answered:\n{words}"))
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_asks_one_question_at_a_time_and_ten_in_all() {
        let of = |asked, waits| may_ask(Questions { asked, waits });
        assert_eq!(of(0, false), Ok(()));
        assert_eq!(of(9, false), Ok(()));
        assert_eq!(of(1, true), Err(ALREADY_ASKED.into()));
        let eleventh = of(10, false).expect_err("the eleventh");
        assert_eq!(
            eleventh,
            "Nothing was asked: you've asked 10 questions in this run; decide yourself, or \
             finish and say what's open."
        );
    }
}
