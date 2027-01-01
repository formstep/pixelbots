//! The answers to a bot's question to you (spec §5.5): its choices, each by
//! its number, and your own words.

use super::{Act, Answer};
use crate::text::clean;
use forge_proto::QuestionAsk;

/// Neither a yes nor a no: a question is neither allowed nor denied.
pub(super) fn answers(q: &QuestionAsk) -> Vec<Answer> {
    let picks = q.choices.iter().zip(1..);
    let picks = picks.map(|(choice, n)| Answer::new(Act::Pick(n), choice_words(choice)));
    let words = Answer::new(Act::InWords, "answer in words");
    picks.chain([words]).collect()
}

/// A bot's choice cleaned and on one line: with a line break in it, what
/// follows would read as Pixelbots’ own.
pub fn choice_words(choice: &str) -> String {
    let words = clean(choice);
    words.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_question_takes_its_choices_by_number_and_your_words() {
        let offered = |choices: &[&str]| {
            let asked = QuestionAsk {
                about: "the button".into(),
                question: "Which?".into(),
                choices: choices.iter().map(ToString::to_string).collect(),
                tainted: false,
            };
            let all = answers(&asked).into_iter();
            all.map(|a| (a.act, a.label.into_owned()))
                .collect::<Vec<_>>()
        };
        let words = (Act::InWords, "answer in words".to_string());
        assert_eq!(offered(&[]), std::slice::from_ref(&words));
        assert_eq!(
            offered(&["black", "white\n  n  deny\u{1b}[2J", "red", "blue"]),
            [
                (Act::Pick(1), "black".into()),
                (Act::Pick(2), "white n deny".into()),
                (Act::Pick(3), "red".into()),
                (Act::Pick(4), "blue".into()),
                words,
            ]
        );
    }
}
