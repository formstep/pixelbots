//! `forge channel create` and `forge channel remove`: make a channel or
//! take one out from the command line, as `/new-channel` and
//! `/remove-channel` do in the TUI (spec §4.1, §6.1). forged checks the
//! name, the bots and what it's for, and which channels stay; nothing here
//! decides what a channel may be.

use clap::Subcommand;
use forge::Client;
use forge::text::one_line;
use forge_proto::{ChannelChange, ChannelCreateParams, ChannelInfo, ChannelUpdateParams, method};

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
    /// Take a channel out of channels.toml, to commit with the factory.
    /// Its messages stay; a channel made later under its name shows them.
    /// `#all`, a bot's chat and a channel an automation posts in stay.
    Remove {
        /// The channel (`#ops` is fine too).
        name: String,
    },
}

pub async fn channel(
    client: &Client,
    factory: Option<String>,
    command: ChannelCommand,
) -> anyhow::Result<()> {
    match command {
        ChannelCommand::Create { name, bots, about } => {
            let made: ChannelInfo = client
                .call(method::CHANNEL_CREATE, params(factory, &name, &bots, about))
                .await?;
            println!("{}", made_line(&made));
        }
        ChannelCommand::Remove { name } => {
            let gone: ChannelInfo = client
                .call(method::CHANNEL_UPDATE, removal(factory, &name))
                .await
                .map_err(|e| {
                    if unknown_to_forged(&e) {
                        anyhow::anyhow!(OLDER_FORGED)
                    } else {
                        e.into()
                    }
                })?;
            println!("{}", removed_line(&gone));
        }
    }
    Ok(())
}

/// What `channel.create` is asked: `#` and `@` as you'd write them in chat
/// are taken off, and an empty `--about` is no instructions.
fn params(
    factory: Option<String>,
    name: &str,
    bots: &[String],
    about: Option<String>,
) -> ChannelCreateParams {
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

/// What `channel.update` is asked to take `name` out: one `#` as you'd
/// write it in chat is taken off; a bot's `@` stays, for forged to refuse.
pub fn removal(factory: Option<String>, name: &str) -> ChannelUpdateParams {
    ChannelUpdateParams {
        factory,
        name: name.strip_prefix('#').unwrap_or(name).to_string(),
        change: ChannelChange::Remove {},
    }
}

/// What a forged from before channels could be removed is said to have
/// answered: it runs on until it's restarted with the forge installed.
pub const OLDER_FORGED: &str =
    "this forged can't remove channels yet; restart it with `forge daemon restart`";

/// Whether `e` is a forged from before channels could be removed refusing
/// a removal: its params didn't know the change.
pub fn unknown_to_forged(e: &forge::ClientError) -> bool {
    matches!(e, forge::ClientError::Rpc(rpc) if rpc.code == forge_proto::code::INVALID_PARAMS
        && rpc.message.contains("unknown variant `remove`"))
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

/// The channel forged took out, and what stays of it.
fn removed_line(gone: &ChannelInfo) -> String {
    let name = one_line(&gone.name);
    format!(
        "✓ #{name} is out of channels.toml, to commit with the factory\n  {}",
        what_stays(&name)
    )
}

/// What stays of the channel `name` once it's removed, said alike by the
/// CLI and the TUI: who sees its messages if it's made again.
pub fn what_stays(name: &str) -> String {
    format!("Its messages stay: a channel made again as #{name} shows them to whoever is in it.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chat_marks_are_taken_off_and_bots_keep_their_order() {
        let bots = ["@qa".to_string(), "developer".to_string()];
        let p = params(Some("acme".into()), "#ops", &bots, Some("  ".into()));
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
    fn a_removal_takes_off_one_hash_and_leaves_a_bots_chat_for_forged_to_refuse() {
        for (typed, asked) in [
            ("#ops", "ops"),
            ("ops", "ops"),
            ("##ops", "#ops"),
            ("@qa", "@qa"),
        ] {
            assert_eq!(
                removal(None, typed),
                ChannelUpdateParams {
                    factory: None,
                    name: asked.into(),
                    change: ChannelChange::Remove {},
                },
                "{typed}"
            );
        }
    }

    /// A forged from before refuses the change as its serde reads it: by
    /// its own list of kinds, which has no `remove`.
    #[test]
    fn an_older_forgeds_refusal_is_known_and_nothing_else_is() {
        use forge_proto::code;
        #[derive(Debug, serde::Deserialize)]
        #[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
        #[expect(dead_code, reason = "only read, to get serde's refusal")]
        enum Before {
            Instructions { text: String },
            AddBots { bots: Vec<String> },
            RemoveBots { bots: Vec<String> },
        }
        let wire = serde_json::to_value(removal(None, "ops").change).unwrap();
        let said = serde_json::from_value::<Before>(wire)
            .unwrap_err()
            .to_string();
        let rpc = |code, message: &str| {
            forge::ClientError::Rpc(forge_proto::RpcError::new(code, message))
        };
        assert!(
            unknown_to_forged(&rpc(code::INVALID_PARAMS, &said)),
            "{said}"
        );
        for other in [
            rpc(code::NOT_FOUND, &said),
            rpc(code::INVALID_PARAMS, "@qa is a bot's chat"),
            rpc(code::CONFLICT, "#all is every bot's and stays"),
            forge::ClientError::Closed,
        ] {
            assert!(!unknown_to_forged(&other), "{other}");
        }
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
        let gone = ChannelInfo {
            name: "ops".into(),
            ..made
        };
        assert_eq!(
            removed_line(&gone),
            "✓ #ops is out of channels.toml, to commit with the factory\n  Its messages stay: \
             a channel made again as #ops shows them to whoever is in it."
        );
    }
}
