//! `forge github …`: connect a folder to its repository on GitHub, with
//! your token, kept on this Mac and never shown.

use clap::Subcommand;
use forge::Client;
use forge::text::clean;
use forge_proto::{GithubConnectParams, GithubConnected, GithubDisconnectParams, method};
use std::io::IsTerminal;

#[derive(Subcommand)]
pub enum GithubCommand {
    /// Connect a folder to its repository on GitHub with a token that can
    /// read it (and, for workflows, open and merge pull requests). The
    /// token is typed hidden, or read from standard input when that isn't a
    /// terminal.
    Connect {
        /// `owner/name`; the one the folder's `origin` names if you leave it
        /// out.
        repo: Option<String>,
        /// The folder, by the name `pixelbots folder list` shows; the main
        /// project's if you leave it out.
        #[arg(long)]
        folder: Option<String>,
    },
    /// Forget the token and every folder's repository on this Mac.
    Disconnect {
        /// Don't ask first.
        #[arg(long)]
        yes: bool,
    },
}

/// What connecting a folder came to.
fn connected_line(done: &GithubConnected) -> String {
    format!(
        "✓ {} is connected to {} on GitHub (its default branch is {})",
        clean(&done.folder),
        clean(&done.repo),
        clean(&done.default_branch)
    )
}

pub async fn github(
    client: &Client,
    factory: Option<String>,
    command: GithubCommand,
) -> anyhow::Result<()> {
    match command {
        GithubCommand::Connect { repo, folder } => {
            let token = if std::io::stdin().is_terminal() {
                rpassword::prompt_password("GitHub token: ")?
            } else {
                std::io::read_to_string(std::io::stdin())?
            };
            let params = GithubConnectParams {
                factory,
                folder,
                repo,
                token,
            };
            let done: GithubConnected = client.call(method::GITHUB_CONNECT, params).await?;
            println!("{}", connected_line(&done));
        }
        GithubCommand::Disconnect { yes } => {
            let question = "Forget the GitHub token and repositories on this Mac?";
            if !super::confirmed(question, yes)? {
                println!("Kept.");
                return Ok(());
            }
            let () = client
                .call(
                    method::GITHUB_DISCONNECT,
                    GithubDisconnectParams { factory },
                )
                .await?;
            println!("✓ GitHub is disconnected on this Mac");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A repository's and its branch's names are GitHub's to give.
    #[test]
    fn what_was_connected_is_printed_without_escapes() {
        let done = GithubConnected {
            folder: "shop\u{1b}[2J".into(),
            repo: "acme/sh\u{1b}]0;pwned\u{7}op".into(),
            default_branch: "ma\u{1b}[31min".into(),
        };
        assert_eq!(
            connected_line(&done),
            "✓ shop is connected to acme/shop on GitHub (its default branch is main)"
        );
    }
}
