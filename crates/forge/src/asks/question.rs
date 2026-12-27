//! The answers to a bot's question to you (spec §5.5): its choices, each by
//! its number, and your own words.

use super::{Act, Answer};
use crate::text::clean;
use forge_proto::QuestionAsk;

/// The key of each choice, the first's first: a question has at most four.
const KEYS: [&[char]; 4] = [&['1'], &['2'], &['3'], &['4']];

/// No `y` or `n`: a question is neither allowed nor denied.
pub(super) fn answers(q: &QuestionAsk) -> Vec<Answer> {
    let picks = q.choices.iter().zip(KEYS).zip(1..);
    let picks =
        picks.map(|((choice, key), n)| Answer::new(key, Act::Pick(n), choice_words(choice)));
    let words = Answer::new(&['e'], Act::InWords, "answer in words");
    picks.chain([words]).collect()
}

/// A bot's choice cleaned and on one line: with a line break in it, what
/// follows would read as Forge's own.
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
            all.map(|a| (a.keys, a.act, a.label.to_string()))
                .collect::<Vec<_>>()
        };
        let words: (&[char], _, _) = (&['e'], Act::InWords, "answer in words".to_string());
        assert_eq!(offered(&[]), std::slice::from_ref(&words));
        assert_eq!(
            offered(&["black", "white\n  n  deny\u{1b}[2J", "red", "blue"]),
            [
                (&['1'][..], Act::Pick(1), "black".into()),
                (&['2'], Act::Pick(2), "white n deny".into()),
                (&['3'], Act::Pick(3), "red".into()),
                (&['4'], Act::Pick(4), "blue".into()),
                words,
            ]
        );
    }
}
