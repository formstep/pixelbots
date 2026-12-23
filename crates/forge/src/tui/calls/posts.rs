//! The calls that send what you write: which runs it would start, and then
//! the message. Reading a channel's messages is the parent module's.

use crate::tui::app::Msg;
use crate::tui::composer::{Outgoing, Posted};
use forge::{Client, ClientError};
use forge_proto::{PostParams, PostPreview, PostResult, method};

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
    let posted = |result: PostResult| Posted {
        bots: result.runs.into_iter().map(|run| run.bot).collect(),
        unknown: result.unknown_mentions,
    };
    Msg::Posted {
        message,
        answer: answer.map(posted).map_err(|e| e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::page_prompt::About;

    /// `params` makes both calls, so what forged was asked about is what
    /// it's sent, the line that says where it's from too.
    #[test]
    fn forged_gets_the_whole_message_for_the_chat_it_goes_to() {
        let message = Outgoing {
            channel: "@lead".into(),
            text: "split it".into(),
            about: Some(About::Board(Some(61))),
        };
        let params = params(Some("acme".into()), &message);
        assert_eq!(params.channel, "@lead");
        assert_eq!(params.text, "split it\nfrom board · #61");
    }
}
