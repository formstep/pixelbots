//! `forge setup`: bots' setups (spec §6.3, ADR 23). Without a bot, which
//! have one and where each is; with one, start its setup run, which asks
//! you in its chat (`forge say -c @<bot> …` answers it there, as the TUI
//! does);
//! `forge setup <bot> later` puts its open setup off.

use forge::Client;
use forge::setups::listed;
use forge_proto::{
    SetupLaterParams, SetupList, SetupListParams, SetupStartParams, SetupStarted, method,
};

/// What to do with a bot's setup other than start it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum When {
    /// Put its open setup off.
    Later,
}

const HOW: &str = "forge setup";

pub async fn setup(
    client: &Client,
    factory: Option<String>,
    bot: Option<String>,
    when: Option<When>,
) -> anyhow::Result<()> {
    match (bot, when) {
        (None, _) => {
            let list: SetupList = client
                .call(method::SETUP_LIST, SetupListParams { factory })
                .await?;
            for l in listed(&list, HOW) {
                println!("{l}");
            }
        }
        (Some(bot), Some(When::Later)) => {
            let bot = bot.trim_start_matches('@').to_string();
            let list: SetupList = client
                .call(method::SETUP_LATER, SetupLaterParams { factory, bot })
                .await?;
            for l in listed(&list, HOW) {
                println!("{l}");
            }
        }
        (Some(bot), None) => {
            let bot = bot.trim_start_matches('@').to_string();
            let started: SetupStarted = client
                .call(method::SETUP_START, SetupStartParams { factory, bot })
                .await?;
            let bot = forge::text::one_line(&started.run.bot);
            println!(
                "started {bot}'s setup as run #{}: it asks you in @{bot}. Answer there in the \
                 TUI, or with `forge say -c @{bot} <answer>`.",
                started.run.number
            );
        }
    }
    Ok(())
}
