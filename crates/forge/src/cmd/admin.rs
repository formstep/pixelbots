//! `forge status`, `doctor`, `factory …`, `secret …` and `daemon …`.

use crate::launch;
use clap::Subcommand;
use forge::{Client, ClientError};
use forge_proto::{
    Check, CheckStatus, DaemonStatus, FactorySummary, InitParams, PathParams, RestartParams,
    SecretInfo, SecretNameParams, SecretSetParams, ValidateResult, code, method, paths,
};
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
        /// Defaults to the folder's name.
        #[arg(long)]
        id: Option<String>,
        #[arg(long)]
        name: Option<String>,
        /// The model its bots run in Claude Code, e.g. `sonnet`. Defaults to
        /// Claude Code's own.
        #[arg(long)]
        model: Option<String>,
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
    /// Store a secret. The value is read hidden.
    Set {
        name: String,
    },
    /// Which secrets are stored (names only).
    List,
    Delete {
        name: String,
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
    let checks: Vec<Check> = client.call(method::DAEMON_DOCTOR, ()).await?;
    let mut failed = false;
    for c in &checks {
        failed |= c.status == CheckStatus::Fail;
        let glyph = forge::glyphs::check(c.status);
        println!("{glyph} {:<22} {}", c.name, c.detail);
    }
    if failed {
        anyhow::bail!("some checks failed");
    }
    Ok(())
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
        } => {
            let path = absolute(&folder)?;
            let base = path
                .file_name()
                .map(|n| n.to_string_lossy().to_lowercase().replace([' ', '_'], "-"))
                .unwrap_or_default();
            let params = InitParams {
                id: id.unwrap_or_else(|| base.clone()),
                name: name.unwrap_or(base),
                model,
                path: path.display().to_string(),
            };
            let f: FactorySummary = registered(client.call(method::FACTORY_INIT, params).await)?;
            println!("{}", factory_line(&f));
            println!(
                "next: link the folder with your code, `forge project link <name> <folder>`, \
                 then run `forge` to talk to the bots. They run in Claude Code, so log in once \
                 with `claude`."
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

pub async fn secret(client: &Client, command: SecretCommand) -> anyhow::Result<()> {
    match command {
        SecretCommand::Set { name } => {
            let value = rpassword::prompt_password(format!("{name}: "))?;
            let s: SecretInfo = client
                .call(method::SECRET_SET, SecretSetParams { name, value })
                .await?;
            println!("✓ {} stored ({})", s.name, s.source.unwrap_or_default());
        }
        SecretCommand::List => {
            let list: Vec<SecretInfo> = client.call(method::SECRET_LIST, ()).await?;
            for s in list {
                let place = s.source.map(|p| format!(" ({p})")).unwrap_or_default();
                println!("{} {}{place}", if s.present { "✓" } else { "·" }, s.name);
            }
        }
        SecretCommand::Delete { name } => {
            let _: SecretInfo = client
                .call(
                    method::SECRET_DELETE,
                    SecretNameParams { name: name.clone() },
                )
                .await?;
            println!("✓ {name} deleted");
        }
    }
    Ok(())
}

pub async fn daemon(command: DaemonCommand) -> anyhow::Result<()> {
    match command {
        DaemonCommand::Start => {
            let client = launch::connect().await?;
            println!("forged {} is running", client.daemon.daemon_version);
        }
        DaemonCommand::Install => {
            launch::install()?;
            println!("✓ forged installed as a login item ({})", launch::LABEL);
        }
        DaemonCommand::Uninstall => {
            launch::uninstall()?;
            println!("✓ login item removed");
        }
        DaemonCommand::Stop if launch::use_launchd() => {
            launch::stop()?;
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
