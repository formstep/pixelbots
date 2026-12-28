//! Model Settings use the channel command contract, not conversation history.

#[cfg(test)]
mod tests;

use crate::tui::app::Msg;
use crate::tui::settings::models::{Action, Call, Reply};
use forge::Client;
use forge_proto::{PostParams, PostPreview, PostResult, method};

pub(super) fn failed(call: Call, why: String) -> Msg {
    let reply = match call.action {
        Action::Read => Reply::Read(Err(why)),
        Action::Save(_) => Reply::Saved(Err(why)),
    };
    Msg::Models(call, reply)
}

pub(super) async fn call(client: &Client, factory: Option<String>, call: Call) -> Msg {
    let Some(factory) = factory else {
        return failed(call, "select a factory before changing models".into());
    };
    let text = match &call.action {
        Action::Read => ":model".into(),
        Action::Save(choice) => choice.command(),
    };
    let params = PostParams {
        factory: Some(factory),
        channel: "all".into(),
        text,
    };
    let reply = match &call.action {
        Action::Read => {
            let result: Result<PostPreview, _> = client.call(method::CHANNEL_PREVIEW, params).await;
            Reply::Read(result.map_err(|e| e.to_string()))
        }
        Action::Save(_) => {
            let result: Result<PostResult, _> = client.call(method::CHANNEL_POST, params).await;
            match result {
                Ok(result) if result.runs.is_empty() => Reply::Saved(Ok(())),
                Ok(_) => Reply::Unavailable(
                    "unexpected runs in response; reload model settings before retrying".into(),
                ),
                Err(error) => Reply::Saved(Err(error.to_string())),
            }
        }
    };
    Msg::Models(call, reply)
}
