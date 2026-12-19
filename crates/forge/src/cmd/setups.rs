//! `forge setup`: bots' setups (spec §6.3, ADR 23). Without a bot, which
//! have one and where each is; with one, start its setup run, which asks
//! you in its chat (`forge say @<bot> …` answers it, as the TUI does).

use forge::Client;
use forge::setups::listed;
use forge_proto::{SetupList, SetupListParams, SetupStartParams, SetupStarted, method};

const HOW: &str = "forge setup";

pub async fn setup(
    client: &Client,
    factory: Option<String>,
    bot: Option<String>,
) -> anyhow::Result<()> {
    match bot {
        None => {
            let list: SetupList = client
                .call(method::SETUP_LIST, SetupListParams { factory })
                .await?;
            for l in listed(&list, HOW) {
                println!("{l}");
            }
        }
        Some(bot) => {
            let bot = bot.trim_start_matches('@').to_string();
            let started: SetupStarted = client
                .call(method::SETUP_START, SetupStartParams { factory, bot })
                .await?;
            let bot = forge::text::one_line(&started.run.bot);
            println!(
                "started {bot}'s setup as run #{}: it asks you in @{bot}. Answer in the TUI, or \
                 with `forge say @{bot} <answer>`.",
                started.run.number
            );
        }
    }
    Ok(())
}
