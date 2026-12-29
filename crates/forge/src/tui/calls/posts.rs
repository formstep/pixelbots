//! The calls that send what you write: which runs it would start, and then
//! the message. Reading a chat's messages is the parent module's.

use crate::tui::app::Msg;
use crate::tui::composer::{Outgoing, Posted};
use crate::tui::roll_call;
use forge::{Client, ClientError};
use forge_proto::{PostParams, PostPreview, PostResult, RunSummary, method};

fn params(factory: Option<String>, message: &Outgoing) -> PostParams {
    PostParams {
        factory,
        channel: message.channel.clone(),
        text: message.whole(),
    }
}

/// Which runs `message` would start, before it's sent.
pub async fn preview(client: &Client, factory: Option<String>, message: Outgoing) -> Msg {
    let params = params(factory, &message);
    let answer: Result<PostPreview, ClientError> =
        client.call(method::CHANNEL_PREVIEW, params).await;
    Msg::Preview {
        message,
        answer: answer.map_err(|e| e.to_string()),
    }
}

/// Post `message`.
pub async fn post(client: &Client, factory: Option<String>, message: Outgoing) -> Msg {
    let params = params(factory, &message);
    let answer: Result<PostResult, ClientError> = client.call(method::CHANNEL_POST, params).await;
    Msg::Posted {
        message,
        answer: answer.map(posted).map_err(|e| e.to_string()),
    }
}

/// What forged says a post did, told apart by the runs' mode: a roll call
/// may well say nothing.
fn posted(result: PostResult) -> Posted {
    let (asked, bots): (Vec<_>, Vec<_>) = result.runs.into_iter().partition(roll_call::is_of_one);
    let ids = |runs: Vec<RunSummary>| runs.into_iter().map(|run| run.bot).collect();
    Posted {
        bots: ids(bots),
        asked: ids(asked),
        unknown: result.unknown_mentions,
        channel: result.message.channel,
        note: result.note,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::app::tests::message;
    use crate::tui::keys::tests::run;
    use crate::tui::page_prompt::About;
    use forge_proto::RunStatus;

    #[test]
    fn a_roll_call_is_told_apart_from_a_run_that_was_started() {
        let of = |number, bot: &str, mode: &str| RunSummary {
            bot: bot.into(),
            mode: mode.into(),
            ..run(number, "all", RunStatus::Queued)
        };
        let result = PostResult {
            message: message(1, "#80", "you", "you", "@all @developer look"),
            runs: vec![
                of(1, "developer", "interactive"),
                of(2, "lead", "roll_call"),
                of(3, "qa", "roll_call"),
            ],
            note: Some("it waits on #80".into()),
            unknown_mentions: vec!["ghost".into()],
        };
        let posted = posted(result);
        assert_eq!(posted.bots, ["developer"]);
        assert_eq!(posted.asked, ["lead", "qa"]);
        assert_eq!(posted.unknown, ["ghost"]);
        assert_eq!(posted.channel, "#80", "where forged put it");
        assert_eq!(posted.note.as_deref(), Some("it waits on #80"));
    }

    #[test]
    fn the_bot_page_posts_only_the_fallback_name_without_changing_card_references() {
        use crate::tui::keys::tests::type_text;
        use crate::tui::places::View;

        for text in crate::tui::composer::tests::structured_drafts() {
            let mut app = crate::tui::project::tests::forty();
            app.go_to_bot("qa", View::Work);
            app.put_keys(crate::tui::app::Focus::Typing);
            type_text(&mut app, &text);
            let outgoing = app.outgoing().expect("a message from qa's page");
            let sent = params(None, &outgoing);
            assert_eq!(sent.text, format!("@qa\n{text}"));
            assert_eq!(
                forge_text::mention_spans(&sent.text)
                    .into_iter()
                    .map(|(_, n)| n)
                    .collect::<Vec<_>>(),
                ["qa"],
                "{text:?}"
            );
            assert_eq!(
                forge_text::card_spans(&sent.text)
                    .into_iter()
                    .map(|(_, n)| n)
                    .collect::<Vec<_>>(),
                forge_text::card_spans(&text)
                    .into_iter()
                    .map(|(_, n)| n)
                    .collect::<Vec<_>>(),
                "{text:?}"
            );
        }
    }

    #[test]
    fn a_leading_table_never_posts_its_code_name_or_card_as_a_recipient() {
        for text in [
            "| A |\n|---|\n| ` @developer #62` |",
            "> | A |\n> |---|\n> | ` @developer #62` |",
        ] {
            assert!(forge_text::mention_spans(text).is_empty());
            assert!(forge_text::card_spans(text).is_empty());
            let outgoing = Outgoing {
                bot: Some("qa".into()),
                ..Outgoing::in_chat("all", text)
            };
            let sent = params(None, &outgoing);
            assert_eq!(sent.text, format!("@qa\n{text}"));
            assert_eq!(
                forge_text::mention_spans(&sent.text)
                    .into_iter()
                    .map(|(_, n)| n)
                    .collect::<Vec<_>>(),
                ["qa"]
            );
            assert!(
                forge_text::card_spans(&sent.text).is_empty(),
                "{}",
                sent.text
            );
        }
    }

    /// `params` makes both calls, so what forged was asked about is what
    /// it's sent, the line that says where it's from too.
    #[test]
    fn forged_gets_the_whole_message_for_the_chat_it_goes_to() {
        let message = Outgoing {
            channel: "all".into(),
            text: "**split** it\n- `literal`\n\n```sh\n@developer #61\n```".into(),
            about: Some(About::Project(Some(61))),
            bot: None,
        };
        let params = params(Some("acme".into()), &message);
        assert_eq!(params.channel, "all");
        assert_eq!(
            params.text,
            "**split** it\n- `literal`\n\n```sh\n@developer #61\n```\nfrom projects · #61"
        );
    }
}
