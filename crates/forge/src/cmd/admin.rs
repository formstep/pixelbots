//! `forge status`, `doctor`, `factory …`, `secret …` and `daemon …`.

use crate::launch::{self, Agent, LABEL};
use anyhow::Context as _;
use clap::Subcommand;
use forge::text::clean;
use forge::{Client, ClientError};
use forge_proto::{
    Check, CheckStatus, DaemonStatus, FactoryParams, FactorySummary, InitParams, PathParams,
    RestartParams, SecretInfo, SecretNameParams, SecretSetParams, ValidateResult, code, method,
    paths,
};
use std::io::IsTerminal;
use std::path::Path;

#[derive(Subcommand)]
pub enum FactoryCommand {
    /// Create a starter factory in a folder and register it. A factory is
    /// your bots and what they may do, kept in its own folder, apart from
    /// the code they work on.
    Init {
        /// A new folder for the factory, not your project's folder, e.g.
        /// `~/factories/shop`.
        folder: String,
        /// Defaults to the folder's name, from its first letter on.
        #[arg(long)]
        id: Option<String>,
        #[arg(long)]
        name: Option<String>,
        /// The model its bots run in Claude Code, e.g. `sonnet`. Defaults to
        /// Claude Code's own.
        #[arg(long)]
        model: Option<String>,
        /// Starter bots to add at once, e.g. `developer,reviewer`, or `all`.
        /// Without it, `forge` suggests bots the first time it opens.
        #[arg(long, value_delimiter = ',')]
        bots: Vec<String>,
    },
    /// Serve an existing factory folder.
    Register { folder: String },
    /// Check a factory folder and list every problem.
    Validate { folder: String },
    /// Load the factory's files again.
    Reload,
    /// List registered factories.
    List,
}

#[derive(Subcommand)]
pub enum SecretCommand {
    /// Set this Mac's value for a secret a bot is granted, e.g.
    /// `STRIPE_TEST_KEY`. The value is typed hidden, or read from standard
    /// input, all of it, when that isn't a terminal (`op read … | forge
    /// secret set NAME`).
    Set { name: String },
    /// The secrets the factory's bots are granted: where each is used and
    /// whether it's set here (names only).
    List,
    /// Remove this Mac's value for a secret.
    Delete {
        name: String,
        /// Don't ask first.
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Subcommand)]
pub enum DaemonCommand {
    /// Start forged (installs the login item on macOS the first time).
    Start,
    /// Stop forged; the next forge command starts it again.
    Stop,
    /// Restart forged; running runs are suspended and continue.
    Restart,
    /// Install forged as a login item (macOS).
    Install,
    /// Remove the login item and stop forged.
    Uninstall,
}

pub async fn status(client: &Client) -> anyhow::Result<()> {
    let s: DaemonStatus = client.call(method::DAEMON_STATUS, ()).await?;
    println!(
        "forged {} (pid {}) · protocol {} · {} active run(s)",
        s.version, s.pid, s.protocol, s.active_runs
    );
    if let Some(build) = launch::check_build(client).await {
        println!("{}", check_line(&build));
    }
    println!("data {}", s.data_dir);
    if s.factories.is_empty() {
        println!("no factory yet; create one with `forge factory init <folder>`");
    }
    for f in &s.factories {
        println!("{}", factory_line(f));
    }
    Ok(())
}

/// `forge me`: show your handle, set it, or clear it.
pub async fn me(client: &Client, handle: Option<String>, clear: bool) -> anyhow::Result<()> {
    let me: forge_proto::MeInfo = if handle.is_some() || clear {
        client
            .call(method::ME_SET, forge_proto::MeSetParams { handle })
            .await?
    } else {
        client.call(method::ME_GET, ()).await?
    };
    match me.handle {
        Some(h) => println!("you're @{h} on this Mac; bots mention you by @{h} or @you"),
        None => println!("no handle yet; bots mention you by @you (set one: `forge me <handle>`)"),
    }
    Ok(())
}

pub async fn doctor(client: &Client) -> anyhow::Result<()> {
    let checks = launch::doctor(client).await?;
    let mut failed = false;
    for c in &checks {
        failed |= c.status == CheckStatus::Fail;
        println!("{}", check_line(c));
    }
    if failed {
        anyhow::bail!("some checks failed");
    }
    Ok(())
}

fn check_line(c: &Check) -> String {
    let glyph = forge::glyphs::check(c.status).glyph;
    format!("{glyph} {:<22} {}", c.name, c.detail)
}

pub async fn factory(
    client: &Client,
    factory: Option<String>,
    command: FactoryCommand,
) -> anyhow::Result<()> {
    match command {
        FactoryCommand::Init {
            folder,
            id,
            name,
            model,
            bots,
        } => {
            let path = absolute(&folder)?;
            let id = id
                .or_else(|| forge::folders::id_of(&path))
                .context("the folder's name has no letter to name the factory by: add `--id`")?;
            let params = InitParams {
                name: name.unwrap_or_else(|| id.clone()),
                id,
                model,
                path: path.display().to_string(),
            };
            let f: FactorySummary = registered(client.call(method::FACTORY_INIT, params).await)?;
            println!("{}", factory_line(&f));
            let picked = !bots.is_empty();
            if picked {
                let bots = if bots.iter().any(|b| b == "all") {
                    let ask = forge_proto::StarterSuggestParams {
                        factory: Some(f.id.clone()),
                        ..Default::default()
                    };
                    let all: forge_proto::StarterSuggestions =
                        client.call(method::STARTER_SUGGEST, ask).await?;
                    all.bots.into_iter().map(|b| b.id).collect()
                } else {
                    bots
                };
                let params = forge_proto::StarterAddParams {
                    factory: Some(f.id.clone()),
                    bots,
                    narrowed: std::collections::BTreeMap::new(),
                };
                let added: forge_proto::StarterAdded =
                    client.call(method::STARTER_ADD, params).await?;
                println!(
                    "added {}.{}",
                    added.bots.join(", "),
                    forge::setups::waiting(&added.setups, "forge setup")
                );
            }
            println!(
                "next: link the folder with your code, `forge project link <name> <folder>`, \
                 then run `forge` in it{}. They run in Claude Code, so log in once with \
                 `claude`.",
                if picked {
                    " to talk to the bots"
                } else {
                    " to pick your bots"
                }
            );
        }
        FactoryCommand::Register { folder } => {
            let path = absolute(&folder)?.display().to_string();
            let f: FactorySummary = registered(
                client
                    .call(method::FACTORY_REGISTER, PathParams { path })
                    .await,
            )?;
            println!("{}", factory_line(&f));
        }
        FactoryCommand::Validate { folder } => {
            let path = absolute(&folder)?.display().to_string();
            let r: ValidateResult = client
                .call(method::FACTORY_VALIDATE, PathParams { path })
                .await?;
            if r.ok {
                println!("✓ {} is valid", r.factory.unwrap_or_default());
            } else {
                for i in &r.issues {
                    println!("× {}: {}", i.file, i.message);
                }
                anyhow::bail!("{} problem(s)", r.issues.len());
            }
        }
        FactoryCommand::Reload => {
            let f: FactorySummary = registered(
                client
                    .call(method::FACTORY_RELOAD, super::factory_params(factory))
                    .await,
            )?;
            println!("{}", factory_line(&f));
        }
        FactoryCommand::List => {
            let list: Vec<FactorySummary> = client.call(method::FACTORY_LIST, ()).await?;
            for f in &list {
                println!("{}", factory_line(f));
            }
        }
    }
    Ok(())
}

pub async fn secret(
    client: &Client,
    factory: Option<String>,
    command: SecretCommand,
) -> anyhow::Result<()> {
    match command {
        SecretCommand::Set { name } => {
            let value = if std::io::stdin().is_terminal() {
                rpassword::prompt_password(format!("{name}: "))?
            } else {
                // All of it: a key file has many lines. forged trims the ends.
                std::io::read_to_string(std::io::stdin())?
            };
            let params = SecretSetParams {
                factory,
                name: name.clone(),
                value,
            };
            let () = client.call(method::SECRET_SET, params).await?;
            println!("✓ {name} set on this Mac");
        }
        SecretCommand::List => {
            let list: Vec<SecretInfo> = client
                .call(method::SECRET_LIST, FactoryParams { factory })
                .await?;
            if list.is_empty() {
                println!("No bot is granted a secret (`secrets` in a bot.toml).");
            }
            for s in list {
                println!("{}", secret_line(&s));
            }
        }
        SecretCommand::Delete { name, yes } => {
            let question = format!("Delete this Mac's value for {name}?");
            if !super::confirmed(&question, yes)? {
                println!("Kept.");
                return Ok(());
            }
            let params = SecretNameParams {
                factory,
                name: name.clone(),
            };
            let () = client.call(method::SECRET_DELETE, params).await?;
            println!("✓ {name} deleted from this Mac");
        }
    }
    Ok(())
}

/// A secret as listed: `✓ STRIPE_TEST_KEY  qa: npm test · last given 2026-12-16 14:03`.
fn secret_line(s: &SecretInfo) -> String {
    let mark = if s.set { "✓" } else { "·" };
    let used: Vec<String> = s
        .used_by
        .iter()
        .map(|u| clean(&format!("{}: {}", u.bot, u.commands.join(", "))))
        .collect();
    let when = s.last_used_ms.and_then(|ms| {
        let t = jiff::Timestamp::from_millisecond(ms).ok()?;
        let local = t.to_zoned(jiff::tz::TimeZone::system());
        Some(format!(
            " · last given {}",
            local.strftime("%Y-%m-%d %H:%M")
        ))
    });
    let unset = if s.set { "" } else { " · not set here" };
    format!(
        "{mark} {}  {}{unset}{}",
        s.name,
        used.join("; "),
        when.unwrap_or_default()
    )
}

/// How long a forged that runs without launchd gets to suspend its runs and
/// end.
const ENDS_WITHIN: std::time::Duration = std::time::Duration::from_secs(120);

pub async fn daemon(command: DaemonCommand) -> anyhow::Result<()> {
    match command {
        DaemonCommand::Start => {
            let client = launch::connect().await?;
            println!("forged {} is running", client.daemon.daemon_version);
        }
        DaemonCommand::Install => {
            let agent = Agent::of_this_mac()?;
            if !agent.loaded() {
                end_the_one_running().await?;
            }
            agent.install()?;
            println!("✓ forged installed as a login item ({LABEL})");
        }
        DaemonCommand::Uninstall => {
            Agent::of_this_mac()?.uninstall()?;
            println!("✓ login item removed");
        }
        DaemonCommand::Stop if launch::use_launchd() && Agent::of_this_mac()?.loaded() => {
            println!("stopping forged; running runs are suspended and continue when it starts");
            Agent::of_this_mac()?.stop()?;
            println!("✓ forged stopped");
        }
        DaemonCommand::Stop | DaemonCommand::Restart => {
            let Ok(client) = Client::connect(&paths::socket_path()).await else {
                println!("forged isn't running");
                return Ok(());
            };
            let _: serde_json::Value = client
                .call(method::DAEMON_RESTART, RestartParams { drain: true })
                .await?;
            println!(
                "✓ forged is stopping; running runs are suspended and continue when it starts"
            );
        }
    }
    Ok(())
}

/// End a forged that runs without launchd: the login item's can't start
/// beside it.
async fn end_the_one_running() -> anyhow::Result<()> {
    let socket = paths::socket_path();
    let Ok(client) = Client::connect(&socket).await else {
        return Ok(());
    };
    println!("stopping the forged that runs; its runs are suspended and continue");
    let _: serde_json::Value = client
        .call(method::DAEMON_RESTART, RestartParams { drain: true })
        .await?;
    let deadline = tokio::time::Instant::now() + ENDS_WITHIN;
    while Client::connect(&socket).await.is_ok() {
        if tokio::time::Instant::now() > deadline {
            anyhow::bail!("the forged that runs is still stopping; try again in a minute");
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    Ok(())
}

fn factory_line(f: &FactorySummary) -> String {
    match &f.problem {
        None => format!(
            "✓ {} · {} · {} bots · {} channels · {}",
            f.id, f.name, f.bots, f.channels, f.path
        ),
        Some(why) => format!("× {} · degraded: {why} · {}", f.id, f.path),
    }
}

/// Print every issue of an invalid factory before failing.
fn registered(result: Result<FactorySummary, ClientError>) -> anyhow::Result<FactorySummary> {
    match result {
        Err(ClientError::Rpc(e)) if e.code == code::INVALID_FACTORY => {
            let issues: Vec<forge_proto::Issue> = e
                .data
                .clone()
                .and_then(|d| serde_json::from_value(d).ok())
                .unwrap_or_default();
            for i in &issues {
                eprintln!("× {}: {}", i.file, i.message);
            }
            Err(e.into())
        }
        other => Ok(other?),
    }
}

fn absolute(folder: &str) -> anyhow::Result<std::path::PathBuf> {
    let path = Path::new(folder);
    Ok(if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()?.join(path)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_proto::SecretUse;

    #[test]
    fn a_secrets_uses_are_printed_without_escapes() {
        let s = SecretInfo {
            name: "STRIPE_TEST_KEY".into(),
            set: true,
            store: "file".into(),
            used_by: vec![SecretUse {
                bot: "qa".into(),
                commands: vec!["npm \u{1b}]0;pwned\u{7}test".into()],
            }],
            last_used_ms: None,
        };
        assert_eq!(secret_line(&s), "✓ STRIPE_TEST_KEY  qa: npm test");
    }
}
