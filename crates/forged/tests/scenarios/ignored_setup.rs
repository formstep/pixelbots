//! A `bot.toml` with a `[setup]`, from when bots interviewed you (ADR 23,
//! 51): the factory loads, and Forge says that it's ignored.

use crate::harness::{Daemon, MAIN, bot_toml, call, history, reload, runs};
use forge::Client;
use forge_proto::{FactoryState, ValidateResult, method};
use serde_json::json;

const IGNORED: &str = "bots/developer/bot.toml: `[setup]` is ignored";

/// What Forge said in the main project's chat of what it ignores.
async fn said(client: &Client) -> Vec<String> {
    let all = history(client, MAIN).await.into_iter();
    let forges = all.filter(|m| m.author_kind == "forge").map(|m| m.text);
    forges.filter(|text| text.contains("ignored")).collect()
}

/// Once, however often it loads; whoever checks the folder is told each
/// time. The skill it names needn't be there.
#[tokio::test(flavor = "multi_thread")]
async fn a_setup_in_a_bots_file_is_ignored_and_said_to_be() {
    let mut d = Daemon::start_with([], |f| {
        bot_toml(f, "developer", "[setup]\nskill = \"gone\"");
    })
    .await;
    let client = d.client().await;
    let told = said(&client).await;
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(told[0].starts_with(IGNORED), "{told:?}");

    assert_eq!(reload(&client).await.state, FactoryState::Ok);
    drop(client);
    d.restart().await;
    let client = d.client().await;
    assert_eq!(said(&client).await, told, "it isn't said again");
    assert_eq!(runs(&client).await, [], "nothing starts it");

    let folder = json!({ "path": d.factory_path().display().to_string() });
    let checked: ValidateResult = call(&client, method::FACTORY_VALIDATE, folder).await;
    assert!(checked.ok, "{checked:?}");
    assert_eq!(checked.issues, [], "it's no problem");
    let [ignored] = checked.ignored.as_slice() else {
        panic!("{checked:?}");
    };
    assert!(format!("{}: {}", ignored.file, ignored.message).starts_with(IGNORED));
}
