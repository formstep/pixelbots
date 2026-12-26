//! `forge setup`: bots' setups (spec §6.3, ADR 23). Without a bot, which
//! have one and where each is; with one, start its setup run, which asks
//! you in its chat (`forge say -c @<bot> …` answers it there; the TUI shows
//! only the lead's); `forge setup <bot> later` puts its open setup off.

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
    // `@qa` is fine too.
    let bot = bot.map(|bot| bot.trim_start_matches('@').to_string());
    let list: SetupList = match (bot, when) {
        (None, _) => {
            client
                .call(method::SETUP_LIST, SetupListParams { factory })
                .await?
        }
        (Some(bot), Some(When::Later)) => {
            client
                .call(method::SETUP_LATER, SetupLaterParams { factory, bot })
                .await?
        }
        (Some(bot), None) => {
            let started: SetupStarted = client
                .call(method::SETUP_START, SetupStartParams { factory, bot })
                .await?;
            let bot = forge::text::one_line(&started.run.bot);
            println!(
                "started {bot}'s setup as run #{}: it asks you in its chat. `forge watch` shows \
                 what, and `forge say -c @{bot} <answer>` answers.",
                started.run.number
            );
            return Ok(());
        }
    };
    for l in listed(&list, HOW) {
        println!("{l}");
    }
    Ok(())
}
