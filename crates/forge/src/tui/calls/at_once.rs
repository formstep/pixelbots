//! The calls for how many bots work at once on this Mac. Why one failed goes
//! on its line in Settings.

use crate::tui::app::Msg;
use forge::Client;
use forge_proto::{BotsAtOnceSetParams, FactoryParams, method};

pub(super) async fn load(client: &Client, factory: Option<String>) -> Msg {
    let params = FactoryParams { factory };
    let now = client.call(method::BOTS_AT_ONCE_GET, params).await;
    Msg::BotsAtOnce(now.map_err(|e| e.to_string()))
}

pub(super) async fn set(client: &Client, factory: Option<String>, runs: u32) -> Msg {
    let params = BotsAtOnceSetParams { factory, runs };
    let kept = client.call(method::BOTS_AT_ONCE_SET, params).await;
    Msg::BotsAtOnceSet(kept.map_err(|e| e.to_string()))
}
