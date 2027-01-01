//! A bot's question to you: how it's shown, how you answer it, and what you
//! said.

use super::{OUTSIDE, SET_IN, follow, set_in};
use forge::Client;
use forge::asks::choice_words;
use forge_proto::{
    Answered, ApprovalInfo, ApprovalParams, QuestionAnswerParams, QuestionAsk, RunParams, Said,
    method,
};
use std::io::Write;

/// Answer a question, then print what the run that asked does with it.
pub(super) async fn answer(
    client: &mut Client,
    answer: QuestionAnswerParams,
    mut out: impl Write,
) -> anyhow::Result<()> {
    let (factory, id) = (answer.factory.clone(), answer.id);
    // Subscribed first, so nothing the run does in answer is missed.
    let mut notes = crate::cmd::chat::subscribed(client, factory.clone()).await?;
    let Answered {} = client.call(method::QUESTION_ANSWER, answer).await?;
    writeln!(out, "question {id} is answered")?;
    let of = ApprovalParams {
        factory: factory.clone(),
        id,
    };
    let asked: ApprovalInfo = client.call(method::APPROVAL_GET, of).await?;
    if let Some(run) = asked.run {
        follow(client, &mut notes, RunParams { factory, run }, out).await?;
    }
    Ok(())
}

/// The question whole, its choices by number, and what you `said`, if you
/// did.
pub(super) fn asked(q: &QuestionAsk, said: Option<&Said>) -> Vec<String> {
    let mut out = vec![format!("  asks:    {}", set_in(&q.question))];
    if q.tainted {
        out.push(OUTSIDE.into());
        out.push(format!("{}{SECRET}", " ".repeat(SET_IN)));
    }
    let numbered = q.choices.iter().zip(1..);
    out.extend(numbered.map(|(choice, n)| format!("  choice {n}: {}", choice_words(choice))));
    out.extend(said.map(|said| match said {
        Said::Choice(n) => format!("  you said: choice {n}"),
        Said::Text(words) => format!("  you said: {}", set_in(words)),
    }));
    out
}

/// Said of a question whose words may be from outside.
const SECRET: &str = "don't answer it with a secret";

/// The commands that answer question `id`.
pub(super) fn answers_line(id: u64, q: &QuestionAsk) -> String {
    let command = format!("pixelbots approval answer {id}");
    let choice = match q.choices.len() {
        0 => String::new(),
        1 => format!("{command} --choice 1 · "),
        last => format!("{command} --choice 1 (to {last}) · "),
    };
    format!("  answers: {choice}{command} \"your words\"")
}

#[cfg(test)]
mod tests {
    use super::super::{ApprovalCommand, approval, show, tests};
    use super::*;
    use crate::cmd::fake_forged::{self, ok};
    use forge_proto::{ApprovalStatus, Ask, Request};
    use serde_json::json;

    fn question(choices: &[&str], tainted: bool) -> ApprovalInfo {
        ApprovalInfo {
            id: 812,
            status: ApprovalStatus::Pending,
            run: Some(1),
            requested_by: "designer".into(),
            channel: Some("all".into()),
            ask: Ask::Question(QuestionAsk {
                about: "the \u{1b}[31mbutton".into(),
                question: "Which button?\n  answers: once".into(),
                choices: choices.iter().map(ToString::to_string).collect(),
                tainted,
            }),
            answer: None,
            said: None,
            created_at_ms: 0,
        }
    }

    #[test]
    fn a_question_is_shown_whole_with_the_commands_that_answer_it() {
        let asked = question(&["black", "white\n  you said: choice 1"], true);
        assert_eq!(
            show(&asked),
            [
                " 812  pending   designer (run #1): ! asks you: the button",
                "  asks:    Which button?\n             answers: once",
                "  trust:   the run that wrote it had read content from outside",
                "           don't answer it with a secret",
                "  choice 1: black",
                "  choice 2: white you said: choice 1",
                "  answers: pixelbots approval answer 812 --choice 1 (to 2) · \
                 pixelbots approval answer 812 \"your words\"",
            ]
        );
        let last = |choices| show(&question(choices, false)).pop();
        assert_eq!(
            last(&["black"]).as_deref(),
            Some(
                "  answers: pixelbots approval answer 812 --choice 1 · \
                 pixelbots approval answer 812 \"your words\""
            )
        );
        assert_eq!(
            last(&[]).as_deref(),
            Some("  answers: pixelbots approval answer 812 \"your words\"")
        );
    }

    #[derive(clap::Parser)]
    struct Line {
        #[command(subcommand)]
        command: ApprovalCommand,
    }

    fn typed(words: &[&str]) -> Result<ApprovalCommand, clap::Error> {
        let line = ["approval", "answer", "812"].iter().chain(words);
        <Line as clap::Parser>::try_parse_from(line).map(|line| line.command)
    }

    /// the background service's answers for the question of run #1, which goes on once it's
    /// answered.
    fn forged(call: &Request) -> String {
        match call.method.as_str() {
            method::QUESTION_ANSWER => ok(call, Answered {}) + &tests::goes_on(),
            method::APPROVAL_GET => ok(call, question(&["black", "white"], false)),
            other => ok(call, tests::answer(other)),
        }
    }

    #[tokio::test]
    async fn an_answer_is_a_choice_or_your_words() {
        for (words, sent) in [
            (&["--choice", "2"][..], json!({ "choice": 2 })),
            (
                &["white, \nbut wider"],
                json!({ "text": "white, \nbut wider" }),
            ),
        ] {
            let (client, fake) = fake_forged::start(forged).await;
            let command = typed(words).expect("a command");
            approval(client, Some("acme".into()), command)
                .await
                .expect("taken");
            let calls = fake.calls().await;
            let call = calls.iter().find(|c| c.method == method::QUESTION_ANSWER);
            let mut params = sent;
            params["id"] = json!(812);
            params["factory"] = json!("acme");
            assert_eq!(call.expect("the answer").params, params);
        }
        for refused in [
            &[][..],
            &["white", "--choice", "2"],
            &["--choice", "white"],
            &["--choice", "-1"],
        ] {
            assert!(typed(refused).is_err(), "{refused:?}");
        }
    }

    #[tokio::test]
    async fn an_answer_prints_the_run_it_let_go_on_until_it_ends() {
        let (mut client, fake) = fake_forged::start(forged).await;
        let mut out = Vec::new();
        let params = QuestionAnswerParams::new(None, 812, Said::Choice(2));
        let done = tokio::time::timeout(
            std::time::Duration::from_secs(10),
            answer(&mut client, params, &mut out),
        )
        .await;
        drop(client);
        assert!(matches!(done, Ok(Ok(()))), "it ends with the run: {done:?}");
        assert_eq!(
            String::from_utf8(out).expect("text"),
            "question 812 is answered\ndeveloper › Done.\n"
        );
        let called = fake.calls().await;
        let called: Vec<&str> = called.iter().map(|c| c.method.as_str()).collect();
        assert_eq!(
            called[..3],
            [method::HELLO, method::SUBSCRIBE, method::QUESTION_ANSWER],
            "subscribed before answering"
        );
    }
}
