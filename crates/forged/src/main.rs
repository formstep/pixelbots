use anyhow::Context as _;
use clap::Parser;
use std::path::{Path, PathBuf};

/// The Forge daemon. Normally started by launchd; `forge` installs and
/// starts it for you.
#[derive(Parser)]
#[command(version, about)]
struct Args {
    /// Where forged keeps its files. Default: `~/Library/Application Support/forge`
    /// on macOS, or `$FORGE_HOME`.
    #[arg(long, env = "FORGE_HOME")]
    data_dir: Option<PathBuf>,

    /// `claude`, or a stand-in such as `forge-fake-claude` to try Forge
    /// without a model. Default: `claude` on your login PATH.
    #[arg(long, env = "FORGE_CLAUDE")]
    claude: Option<PathBuf>,

    /// The Chrome runs' browsers use (`forge browser`). Default: Google
    /// Chrome where it's installed.
    #[arg(long, env = "FORGE_CHROME")]
    chrome: Option<PathBuf>,

    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(clap::Subcommand)]
enum Command {
    /// Forge's tools as an MCP server, for a bot's Claude Code session.
    /// Claude Code starts it; it isn't for running by hand.
    #[command(hide = true)]
    Mcp,
    /// Joins Forge's extension in Chrome to forged. Chrome starts it; it
    /// isn't for running by hand.
    #[command(hide = true)]
    Reader,
}

fn main() -> anyhow::Result<()> {
    let args = Args::parse();
    if let Some(Command::Mcp) = args.command {
        return tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?
            .block_on(forged::bridge::serve());
    }
    if let Some(Command::Reader) = args.command {
        let data_dir = args.data_dir.unwrap_or_else(forge_proto::paths::data_dir);
        let socket = data_dir.join(forge_proto::paths::SOCKET_FILE);
        return forged::reader::host::serve(&socket, std::io::stdin(), std::io::stdout());
    }
    // Before anything is opened, or a program started.
    forged::close_inherited()?;
    // Only your installed Forge, in its default home, uses the Keychain and
    // notifies you.
    let (data_dir, secrets, notices) = if let Some(dir) = args.data_dir {
        let dir = here(&dir)?;
        let store = forged::SecretStore::files(&dir);
        (dir, store, forged::Notices::Off)
    } else {
        let dir = forge_proto::paths::data_dir();
        let store = forged::SecretStore::installed(&dir);
        (dir, store, forged::Notices::Mac)
    };
    let log = here(&forge_proto::paths::log_file())?;
    let claude = match args.claude {
        // A name alone is looked for on your login PATH.
        Some(name) if name.components().count() == 1 => Some(name),
        given => given.as_deref().map(here).transpose()?,
    };
    let chrome = args.chrome.as_deref().map(here).transpose()?;
    // The folder `forge` was typed in may be removed while forged runs, and
    // Claude Code doesn't start in one that's gone. launchd starts it in `/`.
    std::env::set_current_dir("/").context("can't work from /")?;
    tracing::subscriber::set_global_default(forged::log::subscriber(
        std::io::stderr,
        secrets.clone(),
    ))?;

    let cfg = forged::DaemonConfig {
        secrets,
        notices,
        log: Some(log),
        github: forged::github::GithubConfig::github_com(),
        claude,
        browser: forged::BrowserConfig {
            chrome,
            ..forged::BrowserConfig::default()
        },
        // The fake `claude`'s settings, for a development daemon.
        session_env: std::env::vars()
            .filter(|(name, _)| name.starts_with("FORGE_FAKE_"))
            .collect(),
        ..forged::DaemonConfig::in_dir(data_dir)
    };

    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .thread_name("forged")
        .build()?
        .block_on(forged::run(cfg))
}

/// `path` as it's meant where forged is started, for after it left there.
fn here(path: &Path) -> anyhow::Result<PathBuf> {
    std::path::absolute(path).with_context(|| format!("can't find {}", path.display()))
}
