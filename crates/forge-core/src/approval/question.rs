//! A bot's question to you (spec §5.5): what it asks, the limits it's held
//! to, and what you answered.

use crate::memory::{self, Kept, Unkept};
use crate::redact::Redactor;
use serde::{Deserialize, Serialize};

/// The longest that what it's about is, in characters: it stands in a list.
pub const MAX_ABOUT: usize = 60;
/// The longest a question is, in characters.
pub const MAX_QUESTION: usize = 2_000;
/// The most answers it gives to pick from.
pub const MAX_CHOICES: usize = 4;
/// The longest a choice is, in characters.
pub const MAX_CHOICE: usize = 80;
/// The most questions a run asks you.
pub const MAX_IN_A_RUN: u32 = 10;

/// A question a run waits for your answer to: a choice, or your own words.
///
/// It changes nothing by itself, so a run that has read untrusted content
/// may ask too, and its ask says so.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuestionAsk {
    /// What it's about, in a few words.
    pub about: String,
    pub question: String,
    /// The answers to pick from, none for an open question.
    #[serde(default)]
    pub choices: Vec<String>,
    /// Whether the run had read untrusted content when it asked (spec
    /// §16.1).
    pub tainted: bool,
}

/// What you answered a question.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Said {
    /// One of its choices, the first being 1.
    Choice(usize),
    /// Your own words, without secrets.
    Text(String),
}

/// Why a question can't be asked.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Unasked {
    #[error("what the question is about is empty")]
    NoAbout,
    #[error("what the question is about is at most {MAX_ABOUT} characters")]
    LongAbout,
    #[error("the question is at most {MAX_QUESTION} characters")]
    LongQuestion,
    #[error("a question has at most {MAX_CHOICES} choices")]
    Choices,
    #[error("choice {0} is empty")]
    EmptyChoice(usize),
    #[error("choice {0} is over {MAX_CHOICE} characters")]
    LongChoice(usize),
    #[error("choices {0} and {1} are alike")]
    Alike(usize, usize),
    #[error(transparent)]
    Text(#[from] Unkept),
}

impl QuestionAsk {
    /// A question as it's asked, or why it can't be.
    ///
    /// Refused: one over a limit, two choices alike, a character you
    /// wouldn't see, or what looks like a secret to `secrets`. What it's
    /// about and each choice are put on one line.
    pub fn checked(
        about: &str,
        question: &str,
        choices: &[String],
        secrets: &Redactor,
    ) -> Result<Self, Unasked> {
        let about = on_a_line(about);
        if about.is_empty() {
            return Err(Unasked::NoAbout);
        }
        if about.chars().count() > MAX_ABOUT {
            return Err(Unasked::LongAbout);
        }
        if question.trim().chars().count() > MAX_QUESTION {
            return Err(Unasked::LongQuestion);
        }
        if choices.len() > MAX_CHOICES {
            return Err(Unasked::Choices);
        }
        let choices: Vec<String> = choices.iter().map(|choice| on_a_line(choice)).collect();
        for (i, choice) in choices.iter().enumerate() {
            if choice.is_empty() {
                return Err(Unasked::EmptyChoice(i + 1));
            }
            if choice.chars().count() > MAX_CHOICE {
                return Err(Unasked::LongChoice(i + 1));
            }
            let same = |other: &String| other.to_lowercase() == choice.to_lowercase();
            if let Some(first) = choices[..i].iter().position(same) {
                return Err(Unasked::Alike(first + 1, i + 1));
            }
        }
        let kept = |text: &str| memory::text(Kept::ToYou, text, secrets);
        Ok(Self {
            about: kept(&about)?,
            question: kept(question)?,
            choices: choices.iter().map(|c| kept(c)).collect::<Result<_, _>>()?,
            tainted: false,
        })
    }

    /// The choice numbered `n`, the first being 1.
    pub fn choice(&self, n: usize) -> Option<&str> {
        self.choices.get(n.checked_sub(1)?).map(String::as_str)
    }
}

/// `text` on one line, each run of blanks and line ends a space.
fn on_a_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: &str = "tok-4f9a2c7e1b";

    fn checked(about: &str, question: &str, choices: &[&str]) -> Result<QuestionAsk, Unasked> {
        let choices: Vec<String> = choices.iter().map(ToString::to_string).collect();
        let secrets = Redactor::new([SECRET.to_string()]);
        QuestionAsk::checked(about, question, &choices, &secrets)
    }

    #[test]
    fn a_question_is_kept_with_its_lines_and_a_choice_on_one() {
        let asked = checked(
            " which mock\nto build ",
            "\nA or B?\n\n  Both work.\n",
            &["A, in\nthe toolbar", "B"],
        )
        .expect("a question");
        assert_eq!(asked.about, "which mock to build");
        assert_eq!(asked.question, "A or B?\n\n  Both work.");
        assert_eq!(asked.choices, ["A, in the toolbar", "B"]);
        assert_eq!(asked.choice(2), Some("B"));
        assert_eq!((asked.choice(0), asked.choice(3)), (None, None));
    }

    /// What's as long as it may be is asked, whatever its characters take.
    #[test]
    fn a_question_is_held_to_its_limits() {
        let (about, question, choice) = ("é".repeat(60), "é".repeat(2_000), "é".repeat(80));
        let most = [choice.as_str(), "b", "c", "d"];
        checked(&about, &question, &most).expect("as long as it may be");
        let long = |text: &str| format!("{text}é");
        for (refused, why) in [
            (checked(" ", "q", &[]), "about is empty"),
            (checked(&long(&about), "q", &[]), "at most 60 characters"),
            (checked("a", " \n", &[]), "the question is empty"),
            (
                checked("a", &long(&question), &[]),
                "at most 2000 characters",
            ),
            (
                checked("a", "q", &["a", "b", "c", "d", "e"]),
                "at most 4 choices",
            ),
            (checked("a", "q", &["a", " "]), "choice 2 is empty"),
            (
                checked("a", "q", &[&long(&choice)]),
                "choice 1 is over 80 characters",
            ),
            (
                checked("a", "q", &["Yes", "no", " yes"]),
                "choices 1 and 3 are alike",
            ),
            (checked("a", "q\u{202e}", &[]), "U+202E"),
            (checked("a", "q", &["a\u{200b}"]), "U+200B"),
        ] {
            let said = refused.expect_err(why).to_string();
            assert!(said.contains(why), "{why}: {said}");
        }
    }

    #[test]
    fn a_secret_isnt_asked_wherever_it_stands() {
        let with = format!("is it {SECRET}?");
        for refused in [
            checked(&with, "q", &[]),
            checked("a", &with, &[]),
            checked("a", "q", &["no", &with]),
        ] {
            let said = refused.expect_err("a secret").to_string();
            assert_eq!(
                said,
                "the question holds what looks like a secret, and secrets never go in a question"
            );
        }
    }

    #[test]
    fn an_answer_is_a_choice_or_words() {
        use serde_json::json;
        for (said, stored) in [
            (Said::Choice(2), json!({ "choice": 2 })),
            (Said::Text("B".into()), json!({ "text": "B" })),
        ] {
            assert_eq!(serde_json::to_value(&said).expect("JSON"), stored);
            assert_eq!(serde_json::from_value::<Said>(stored).expect("read"), said);
        }
        for bad in [json!({ "choice": 1, "text": "B" }), json!({}), json!(2)] {
            serde_json::from_value::<Said>(bad.clone()).expect_err(&bad.to_string());
        }
    }
}
