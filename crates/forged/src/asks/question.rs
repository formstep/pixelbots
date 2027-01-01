//! What the notices of a bot's question to you say (spec §5.5): that it
//! asks, and what you answered. The question itself is on its card: a notice
//! has only what it's about.

use super::notices::quoted;
use forge_core::approval::{QuestionAsk, Said};
use forge_core::redact::Redactor;

/// That `bot` asks, in a line: `designer asks you about "which mock to
/// build"`.
pub fn asking(bot: &str, ask: &QuestionAsk, secrets: &Redactor) -> String {
    format!("{bot} asks you about {}", quoted(&ask.about, secrets))
}

/// The notice posted where the run asks: `what` it asks (its [`asking`]
/// line), what shows it whole and how to answer it, with one of its
/// `choices` if it has some.
pub fn asked(what: &str, id: i64, choices: usize) -> String {
    let pick = match choices {
        0 => String::new(),
        1 => format!("`pixelbots approval answer {id} --choice 1` or "),
        n => format!("`pixelbots approval answer {id} --choice 1` (to {n}) or "),
    };
    format!(
        "{what}. It waits for your answer: in the Mac app, or `pixelbots approval show {id}`, then \
         {pick}`pixelbots approval answer {id} \"your words\"`."
    )
}

/// The notice posted when you answer.
pub fn answered(bot: &str, ask: &QuestionAsk, said: &Said, secrets: &Redactor) -> String {
    let words = match said {
        Said::Choice(n) => ask.choice(*n).unwrap_or_default(),
        Said::Text(words) => words,
    };
    format!("You answered {bot}: {}", quoted(words, secrets))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn question(about: &str) -> QuestionAsk {
        QuestionAsk {
            about: about.into(),
            question: "A or B?".into(),
            choices: vec!["A".into(), "B, in \"each\" row's menu".into()],
            tainted: false,
        }
    }

    #[test]
    fn a_notice_says_what_its_about_and_how_to_answer() {
        let ask = question("which mock\". You answered: \"A");
        let what = asking("designer", &ask, &Redactor::default());
        assert_eq!(
            what, "designer asks you about \"which mock'. You answered: 'A\"",
            "its words don't end their quotes"
        );
        let how = "It waits for your answer: in the Mac app, or `pixelbots approval show 8`, then";
        let words = "`pixelbots approval answer 8 \"your words\"`.";
        assert_eq!(asked("w", 8, 0), format!("w. {how} {words}"));
        let one = "`pixelbots approval answer 8 --choice 1`";
        assert_eq!(asked("w", 8, 1), format!("w. {how} {one} or {words}"));
        assert_eq!(
            asked("w", 8, 2),
            format!("w. {how} {one} (to 2) or {words}")
        );
    }

    #[test]
    fn a_notice_of_your_answer_has_it_on_a_line_without_secrets() {
        let secrets = Redactor::new(["tok-4f9a2c7e1b".to_string()]);
        let says = |said| answered("designer", &question("mock"), &said, &secrets);
        assert_eq!(
            says(Said::Choice(2)),
            "You answered designer: \"B, in 'each' row's menu\""
        );
        assert_eq!(
            says(Said::Text("B,\nwith tok-4f9a2c7e1b".into())),
            "You answered designer: \"B, with [redacted]\""
        );
    }
}
