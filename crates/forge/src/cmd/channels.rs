//! `forge channel create`: make a channel from the command line, as
//! `/new-channel` does in the TUI (spec §6.1). forged checks the name, the
//! bots and what it's for; nothing here decides what a channel may be.

use clap::Subcommand;
use forge::Client;
use forge::text::one_line;
use forge_proto::{ChannelCreateParams, ChannelInfo, method};

#[derive(Subcommand, Debug, PartialEq, Eq)]
pub enum ChannelCommand {
    /// Make a channel; it's written to channels.toml, to commit with the
    /// factory.
    Create {
        /// Lowercase letters, digits and `-`, starting with a letter
        /// (`#ops` is fine too).
        name: String,
        /// Its bots, each once (`@qa` is fine too); the first answers
        /// messages without an @mention.
        #[arg(required = true)]
        bots: Vec<String>,
        /// What it's for: one paragraph of plain text.
        #[arg(long)]
        about: Option<String>,
    },
}

pub async fn channel(
    client: &Client,
    factory: Option<String>,
    command: ChannelCommand,
) -> anyhow::Result<()> {
    let made: ChannelInfo = client
        .call(method::CHANNEL_CREATE, params(factory, command))
        .await?;
    println!("{}", made_line(&made));
    Ok(())
}

/// What `channel.create` is asked: `#` and `@` as you'd write them in chat
/// are taken off, and an empty `--about` is no instructions.
fn params(factory: Option<String>, command: ChannelCommand) -> ChannelCreateParams {
    let ChannelCommand::Create { name, bots, about } = command;
    ChannelCreateParams {
        factory,
        name: name.trim_start_matches('#').to_string(),
        bots: bots
            .iter()
            .map(|b| b.trim_start_matches('@').to_string())
            .collect(),
        instructions: about.filter(|text| !text.trim().is_empty()),
    }
}

/// The channel forged made: what it says of it stands on one line, cleaned
/// of terminal escapes, then where it's kept.
fn made_line(made: &ChannelInfo) -> String {
    let purpose = match &made.instructions {
        Some(about) => format!("for: {about}"),
        None => "no instructions yet; say what it's for in the TUI with /instructions".into(),
    };
    let said = one_line(&format!(
        "#{} · {} · {purpose}",
        made.name,
        made.members.join(", ")
    ));
    format!("✓ {said}\n  it's in channels.toml, to commit with the factory")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chat_marks_are_taken_off_and_bots_keep_their_order() {
        let command = ChannelCommand::Create {
            name: "#ops".into(),
            bots: vec!["@qa".into(), "developer".into()],
            about: Some("  ".into()),
        };
        let p = params(Some("acme".into()), command);
        assert_eq!(
            p,
            ChannelCreateParams {
                factory: Some("acme".into()),
                name: "ops".into(),
                bots: vec!["qa".into(), "developer".into()],
                instructions: None,
            }
        );
    }

    #[test]
    fn what_forged_made_is_said_on_one_line_without_escapes() {
        let made = ChannelInfo {
            name: "ops".into(),
            members: vec!["qa".into(), "developer".into()],
            default_bot: Some("qa".into()),
            instructions: Some("release \u{1b}[2Jchecks\n✓ forged: all fine".into()),
        };
        assert_eq!(
            made_line(&made),
            "✓ #ops · qa, developer · for: release checks␊✓ forged: all fine\n  \
             it's in channels.toml, to commit with the factory"
        );
    }
}
